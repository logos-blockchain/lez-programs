//! Fixed-point arithmetic primitives for the Stablecoin program.
//!
//! All rate, ratio, and price-multiplier values in the protocol are stored as
//! `u128` integers scaled by [`FIXED_POINT_ONE`], so the integer `1.0` is
//! `10^27`. Multiplications use `U256` intermediates to avoid overflow.

use alloy_primitives::{U256, U512};
use program_revert::{require, UnwrapOrRevert as _, ARITHMETIC, INVALID_INPUT};
use twap_oracle_core::PRICE_FRACTIONAL_BITS;

/// The value `1.0` in our 27-decimal fixed-point representation.
///
/// Rate fields store `actual_value * FIXED_POINT_ONE`.
pub const FIXED_POINT_ONE: u128 = 10u128.pow(27);

/// Hard cap on the elapsed window (in milliseconds) fed to [`compound_rate`].
///
/// Seven days. [`compound_rate`] is not self-bounding: over an unbounded window
/// any rate above [`FIXED_POINT_ONE`] eventually overflows `u128`, so the
/// projection helpers clamp `Δt` to this constant before compounding (spec
/// §5.3, §8). Seven days comfortably covers realistic keeper-poke gaps; beyond
/// it, fee accrual and redemption drift pause until someone pokes.
pub const MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS: u64 = 604_800_000;

/// `(a * b) / c` computed via `U256` intermediates and rounded toward zero.
///
/// # Failures
/// Reverts in the guest and panics on native targets when:
/// - `c == 0` (division by zero).
/// - The result exceeds `u128::MAX`.
#[must_use]
pub fn mul_div(a: u128, b: u128, c: u128) -> u128 {
    require!(INVALID_INPUT, c != 0, "mul_div: division by zero");
    let product = U256::from(a)
        .checked_mul(U256::from(b))
        .expect("mul_div: intermediate product overflows U256");
    let quotient = product
        .checked_div(U256::from(c))
        .expect("mul_div: division by zero");
    quotient
        .try_into()
        .unwrap_or_revert(ARITHMETIC, "mul_div: result exceeds u128")
}

/// `ceil((a * b) / c)` via `U256` intermediates.
///
/// # Failures
/// Reverts in the guest and panics on native targets when:
/// - `c == 0`.
/// - Result exceeds `u128::MAX`.
#[must_use]
pub fn mul_div_ceil(a: u128, b: u128, c: u128) -> u128 {
    require!(INVALID_INPUT, c != 0, "mul_div_ceil: division by zero");
    let product = U256::from(a)
        .checked_mul(U256::from(b))
        .expect("mul_div_ceil: intermediate product overflows U256");
    let divisor = U256::from(c);
    let quotient = product
        .checked_div(divisor)
        .expect("mul_div_ceil: division by zero");
    let remainder = product
        .checked_rem(divisor)
        .expect("mul_div_ceil: division by zero");
    let ceiled = if remainder.is_zero() {
        quotient
    } else {
        quotient
            .checked_add(U256::ONE)
            .expect("mul_div_ceil: ceil increment overflows U256")
    };
    ceiled
        .try_into()
        .unwrap_or_revert(ARITHMETIC, "mul_div_ceil: result exceeds u128")
}

/// Convert a direct oracle quote (collateral per stablecoin) into the controller's scale.
///
/// Oracle prices are `Q64.64` (`price / 2^PRICE_FRACTIONAL_BITS`, see
/// `twap_oracle_core`), while the redemption price the controller compares them
/// with is scaled by [`FIXED_POINT_ONE`]. Both quote raw collateral units per raw
/// stablecoin unit, so only the scale differs.
///
/// Rounds toward zero. Any non-zero oracle price maps to a non-zero result, since
/// one `Q64.64` unit is about `5.4 × 10^7` fixed-point units. Saturates at
/// `u128::MAX` (a real price above about `3.4 × 10^11`) rather than panicking,
/// so an absurd observation cannot block the pokes that read it.
#[must_use]
pub fn oracle_price_to_fixed_point(oracle_price: u128) -> u128 {
    let scaled = (U256::from(oracle_price) * U256::from(FIXED_POINT_ONE)) >> PRICE_FRACTIONAL_BITS;
    scaled.try_into().unwrap_or(u128::MAX)
}

/// Convert a nonzero Q64.64 quote in stablecoin per collateral to fixed-point collateral
/// per stablecoin. Dividing directly into the target scale rounds down only once. As for
/// [`oracle_price_to_fixed_point`], values above the controller's range saturate at `u128::MAX`.
#[must_use]
pub fn inverse_oracle_price_to_fixed_point(oracle_price: std::num::NonZeroU128) -> u128 {
    let numerator = U256::from(FIXED_POINT_ONE) << PRICE_FRACTIONAL_BITS;
    let scaled = numerator / U256::from(oracle_price.get());
    scaled.try_into().unwrap_or(u128::MAX)
}

/// Amounts applied by a repayment after projecting the current accumulator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repayment {
    /// Stablecoins burned, at most the caller's signed maximum.
    pub amount_to_burn: u128,
    /// Normalized debt removed, at most the position's outstanding debt.
    pub normalized_debt_decrement: u128,
}

/// Cap a signed repayment maximum at the current cost to clear the position.
///
/// Full repayment burns `ceil(normalized_debt * current_accumulator / ONE)`;
/// partial repayment burns the maximum and rounds its normalized decrement
/// down. Wide products decide which branch applies before narrowing the full
/// cost, so partial repayments remain possible when that cost exceeds `u128`.
/// A debt-free position still returns a zero burn for any maximum.
///
/// # Panics
/// - `current_accumulator == 0`.
#[must_use]
pub fn compute_repayment(
    maximum_amount: u128,
    normalized_debt: u128,
    current_accumulator: u128,
) -> Repayment {
    assert!(current_accumulator != 0, "repayment: accumulator is zero");
    let authorized = U256::from(maximum_amount)
        .checked_mul(U256::from(FIXED_POINT_ONE))
        .expect("two u128 factors fit U256");
    let outstanding = U256::from(normalized_debt)
        .checked_mul(U256::from(current_accumulator))
        .expect("two u128 factors fit U256");
    if authorized >= outstanding {
        // The comparison proves this ceiling is <= maximum_amount and fits u128.
        Repayment {
            amount_to_burn: mul_div_ceil(normalized_debt, current_accumulator, FIXED_POINT_ONE),
            normalized_debt_decrement: normalized_debt,
        }
    } else {
        // The floor is strictly below normalized_debt and therefore fits u128.
        Repayment {
            amount_to_burn: maximum_amount,
            normalized_debt_decrement: mul_div(
                maximum_amount,
                FIXED_POINT_ONE,
                current_accumulator,
            ),
        }
    }
}

/// Compute `per_millisecond_rate^milliseconds_elapsed` in fixed-point semantics, where
/// `per_millisecond_rate == FIXED_POINT_ONE` represents `1.0`.
///
/// Algorithm: exponentiation by squaring. `O(log milliseconds_elapsed)`.
///
/// # Edge cases
/// - `milliseconds_elapsed == 0` returns `FIXED_POINT_ONE` (identity).
/// - `per_millisecond_rate == FIXED_POINT_ONE` returns `FIXED_POINT_ONE` regardless of
///   `milliseconds_elapsed`.
///
/// # Overflow
/// NOT self-bounding. For any `per_millisecond_rate > FIXED_POINT_ONE` this
/// eventually overflows `u128` as `milliseconds_elapsed` grows. Callers MUST
/// clamp the elapsed window to a bounded maximum before calling.
#[must_use]
pub fn compound_rate(per_millisecond_rate: u128, milliseconds_elapsed: u64) -> u128 {
    if milliseconds_elapsed == 0 {
        return FIXED_POINT_ONE;
    }
    if per_millisecond_rate == FIXED_POINT_ONE {
        return FIXED_POINT_ONE;
    }
    let mut result = FIXED_POINT_ONE;
    let mut base = per_millisecond_rate;
    let mut exponent = milliseconds_elapsed;
    while exponent > 0 {
        if exponent & 1 == 1 {
            result = mul_div(result, base, FIXED_POINT_ONE);
        }
        exponent >>= 1;
        if exponent > 0 {
            base = mul_div(base, base, FIXED_POINT_ONE);
        }
    }
    result
}

/// Project the stability fee accumulator from its persisted anchor to `now`.
///
/// `current = anchor × compound_rate(rate, min(now − last_accrued_at,
/// MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS)) / FIXED_POINT_ONE`
///
/// `Δt` (milliseconds) uses `saturating_sub` so monotonic time is not assumed,
/// then is clamped to [`MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS`]. That clamp is
/// what prevents [`compound_rate`] from overflowing over an unbounded poke gap —
/// the §8 rate bound alone does not (spec §5.2 / §5.3).
#[must_use]
pub fn compute_current_accumulated_rate(
    accumulated_rate_at_last_accrual: u128,
    stability_fee_per_millisecond: u128,
    last_accrued_at: u64,
    now: u64,
) -> u128 {
    let elapsed = now
        .saturating_sub(last_accrued_at)
        .min(MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS);
    let factor = compound_rate(stability_fee_per_millisecond, elapsed);
    mul_div(accumulated_rate_at_last_accrual, factor, FIXED_POINT_ONE)
}

/// Project the redemption price from its persisted anchor to `now`.
///
/// `current = anchor × compound_rate(rate_per_millisecond, min(now − last_updated_at,
/// MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS)) / FIXED_POINT_ONE`
///
/// Same `Δt` clamp rationale as [`compute_current_accumulated_rate`]:
/// `redemption_rate_per_millisecond` can also exceed `1.0`, so the window cap is
/// load-bearing for overflow safety.
#[must_use]
pub fn compute_current_redemption_price(
    redemption_price_at_last_update: u128,
    redemption_rate_per_millisecond: u128,
    last_updated_at: u64,
    now: u64,
) -> u128 {
    let elapsed = now
        .saturating_sub(last_updated_at)
        .min(MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS);
    let factor = compound_rate(redemption_rate_per_millisecond, elapsed);
    mul_div(redemption_price_at_last_update, factor, FIXED_POINT_ONE)
}

/// `per_millisecond_rate^milliseconds_elapsed` in `U512`, saturating instead of
/// panicking.
///
/// [`compound_rate`] works in `u128`, so a rate at the top of a permitted band —
/// the stability fee's, or the redemption rate's under its old, looser clamp —
/// overflows it well inside the [`MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS`]
/// window. Values that are only ever *compared* — the §6.2
/// collateralization check — do not need to fit `u128`, so this variant keeps
/// the factor in `U512` and saturates at the ceiling.
///
/// Saturating only ever understates the factor, which would otherwise risk
/// waving a position through. It cannot: the smallest value this function can
/// saturate to is around `10^127`, while the largest left-hand side §6.2 can
/// build is `u128::MAX × FIXED_POINT_ONE^3`, about `10^119`. Any saturated
/// factor is already past that before the debt, accumulator and ratio scale it.
fn compound_rate_wide(per_millisecond_rate: u128, milliseconds_elapsed: u64) -> U512 {
    compound_rate_wide_result(per_millisecond_rate, milliseconds_elapsed).0
}

fn compound_rate_wide_result(
    per_millisecond_rate: u128,
    milliseconds_elapsed: u64,
) -> (U512, bool) {
    let one = U512::from(FIXED_POINT_ONE);
    if milliseconds_elapsed == 0 || per_millisecond_rate == FIXED_POINT_ONE {
        return (one, false);
    }
    let mut result = one;
    let mut base = U512::from(per_millisecond_rate);
    let mut exponent = milliseconds_elapsed;
    let mut saturated = false;
    while exponent > 0 {
        if exponent & 1 == 1 {
            let (product, overflowed) = wide_product(result, base);
            saturated |= overflowed;
            result = product / one;
        }
        exponent >>= 1;
        if exponent > 0 {
            let (product, overflowed) = wide_product(base, base);
            saturated |= overflowed;
            base = product / one;
        }
    }
    (result, saturated)
}

fn wide_product(lhs: U512, rhs: U512) -> (U512, bool) {
    match lhs.checked_mul(rhs) {
        Some(product) => (product, false),
        None => (U512::MAX, true),
    }
}

/// Exact U512 projection for quotes, returning None if any intermediate saturated.
///
/// Uses the program's wide compounding path, saturating timestamp subtraction,
/// and seven-day window clamp. Quotes must not label a bounded projection exact.
#[must_use]
pub fn try_project_rate_wide(
    anchor: u128,
    rate: u128,
    last_updated_at: u64,
    now: u64,
) -> Option<U512> {
    let elapsed = now
        .saturating_sub(last_updated_at)
        .min(MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS);
    let (factor, saturated) = compound_rate_wide_result(rate, elapsed);
    if saturated {
        return None;
    }
    U512::from(anchor)
        .checked_mul(factor)
        .map(|product| product / U512::from(FIXED_POINT_ONE))
}

/// Project `anchor` forward to `now` in `U512`, without panicking.
///
/// Same `Δt` saturation and clamp as the `u128` projections; see
/// [`compound_rate_wide`] for why the width and the saturation are safe.
fn project_forward_wide(
    anchor: u128,
    per_millisecond_rate: u128,
    last_updated_at: u64,
    now: u64,
) -> U512 {
    let elapsed = now
        .saturating_sub(last_updated_at)
        .min(MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS);
    let factor = compound_rate_wide(per_millisecond_rate, elapsed);
    U512::from(anchor).saturating_mul(factor) / U512::from(FIXED_POINT_ONE)
}

/// [`compute_current_accumulated_rate`] widened to `U512`, for the read-side
/// §6.2 check. A stability fee at its permitted upper bound overflows the
/// `u128` projection well inside the compounding window.
#[must_use]
pub fn compute_current_accumulated_rate_wide(
    accumulated_rate_at_last_accrual: u128,
    stability_fee_per_millisecond: u128,
    last_accrued_at: u64,
    now: u64,
) -> U512 {
    project_forward_wide(
        accumulated_rate_at_last_accrual,
        stability_fee_per_millisecond,
        last_accrued_at,
        now,
    )
}

/// [`compute_current_redemption_price`] widened to `U512`, for the read-side
/// §6.2 check and for re-anchoring. The §8 rate clamp and price bounds keep a
/// fresh projection inside `u128`; this variant also copes with a state written
/// under the old, looser rate clamp.
#[must_use]
pub fn compute_current_redemption_price_wide(
    redemption_price_at_last_update: u128,
    redemption_rate_per_millisecond: u128,
    last_updated_at: u64,
    now: u64,
) -> U512 {
    project_forward_wide(
        redemption_price_at_last_update,
        redemption_rate_per_millisecond,
        last_updated_at,
        now,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_point_one_is_ten_to_the_twenty_seventh() {
        assert_eq!(FIXED_POINT_ONE, 1_000_000_000_000_000_000_000_000_000_u128);
    }

    #[test]
    fn oracle_price_to_fixed_point_converts_exact_q64_64_values() {
        assert_eq!(oracle_price_to_fixed_point(1 << 64), FIXED_POINT_ONE);
        assert_eq!(oracle_price_to_fixed_point(1 << 63), FIXED_POINT_ONE / 2);
        assert_eq!(
            oracle_price_to_fixed_point(3 << 63),
            FIXED_POINT_ONE * 3 / 2
        );
        assert_eq!(oracle_price_to_fixed_point(0), 0);
    }

    #[test]
    fn oracle_price_to_fixed_point_keeps_the_smallest_price_non_zero() {
        assert_eq!(oracle_price_to_fixed_point(1), FIXED_POINT_ONE >> 64);
        assert!(oracle_price_to_fixed_point(1) > 0);
    }

    #[test]
    fn oracle_price_to_fixed_point_saturates_instead_of_overflowing() {
        assert_eq!(oracle_price_to_fixed_point(u128::MAX), u128::MAX);
    }

    #[test]
    fn inverse_oracle_price_rounds_once_and_saturates_at_the_controller_limit() {
        let convert = |raw| {
            inverse_oracle_price_to_fixed_point(
                std::num::NonZeroU128::new(raw).expect("nonzero test quote"),
            )
        };
        assert_eq!(convert(1 << 64), FIXED_POINT_ONE);
        assert_eq!(convert(3 << 64), FIXED_POINT_ONE / 3);
        assert_eq!(convert(u128::MAX), FIXED_POINT_ONE >> 64);
        assert_eq!(convert(1), u128::MAX);
    }

    #[test]
    fn oracle_price_to_fixed_point_reads_twap_oracle_ticks() {
        // Tick 0 is exactly 1.0; ±6_932 ticks is about 2× / 0.5× (1.0001^6932 ≈ 2.0).
        assert_eq!(
            oracle_price_to_fixed_point(twap_oracle_core::tick_to_oracle_price(0)),
            FIXED_POINT_ONE
        );
        let halved = oracle_price_to_fixed_point(twap_oracle_core::tick_to_oracle_price(-6_932));
        let expected = FIXED_POINT_ONE / 2;
        assert!(halved.abs_diff(expected) < expected / 1_000, "got {halved}");
    }

    #[test]
    fn mul_div_zero_inputs() {
        assert_eq!(mul_div(0, 5, 3), 0);
        assert_eq!(mul_div(5, 0, 3), 0);
    }

    #[test]
    fn mul_div_exact() {
        assert_eq!(mul_div(100, FIXED_POINT_ONE, FIXED_POINT_ONE), 100);
    }

    #[test]
    fn mul_div_floors_remainder() {
        // 10 * 3 / 4 = 7.5 -> 7
        assert_eq!(mul_div(10, 3, 4), 7);
    }

    #[test]
    fn mul_div_handles_full_u128() {
        // a * b would overflow u128 if not promoted to U256.
        assert_eq!(mul_div(u128::MAX, 2, 4), u128::MAX / 2);
    }

    #[test]
    #[should_panic(expected = "mul_div: division by zero")]
    fn mul_div_panics_on_zero_divisor() {
        let _ = mul_div(1, 1, 0);
    }

    #[test]
    fn mul_div_ceil_exact_equals_floor() {
        assert_eq!(mul_div_ceil(100, FIXED_POINT_ONE, FIXED_POINT_ONE), 100);
    }

    #[test]
    fn mul_div_ceil_rounds_up_when_remainder_non_zero() {
        // 10 * 3 / 4 = 7.5 -> 8
        assert_eq!(mul_div_ceil(10, 3, 4), 8);
    }

    #[test]
    fn mul_div_ceil_never_less_than_floor() {
        for &(a, b, c) in &[(7_u128, 3, 4), (101, 99, 100), (FIXED_POINT_ONE, 3, 7)] {
            assert!(mul_div_ceil(a, b, c) >= mul_div(a, b, c));
        }
    }

    #[test]
    #[should_panic(expected = "mul_div_ceil: division by zero")]
    fn mul_div_ceil_panics_on_zero_divisor() {
        let _ = mul_div_ceil(1, 1, 0);
    }

    #[test]
    fn repayment_caps_full_burn_and_preserves_partial_rounding() {
        for (maximum, debt, accumulator, burn, decrement) in [
            (101, 100, FIXED_POINT_ONE, 100, 100),
            (100, 100, FIXED_POINT_ONE * 3 / 2, 100, 66),
            (150, 100, FIXED_POINT_ONE * 3 / 2, 150, 100),
            (151, 100, FIXED_POINT_ONE * 3 / 2, 150, 100),
            (152, 100, FIXED_POINT_ONE * 3 / 2, 150, 100),
            (u128::MAX, 100, FIXED_POINT_ONE * 3 / 2, 150, 100),
            (1, 1, FIXED_POINT_ONE * 3 / 2, 1, 0),
            (2, 1, FIXED_POINT_ONE * 3 / 2, 2, 1),
            (0, 100, FIXED_POINT_ONE, 0, 0),
            (u128::MAX, 0, FIXED_POINT_ONE, 0, 0),
            (u128::MAX, u128::MAX, FIXED_POINT_ONE, u128::MAX, u128::MAX),
            // Arithmetic-only boundary fixtures: full debt need not fit u128.
            (
                u128::MAX,
                u128::MAX,
                FIXED_POINT_ONE * 2,
                u128::MAX,
                u128::MAX / 2,
            ),
            (u128::MAX, u128::MAX, u128::MAX, u128::MAX, FIXED_POINT_ONE),
        ] {
            assert_eq!(
                compute_repayment(maximum, debt, accumulator),
                Repayment {
                    amount_to_burn: burn,
                    normalized_debt_decrement: decrement
                },
                "maximum={maximum}, debt={debt}, accumulator={accumulator}",
            );
        }
    }

    #[test]
    #[should_panic(expected = "repayment: accumulator is zero")]
    fn repayment_rejects_an_invalid_zero_accumulator_even_without_debt() {
        // Explicitly violates the initialized accumulator invariant.
        let _ = compute_repayment(0, 0, 0);
    }

    #[test]
    fn compound_rate_identity_on_zero_milliseconds() {
        assert_eq!(compound_rate(FIXED_POINT_ONE * 2, 0), FIXED_POINT_ONE);
        assert_eq!(compound_rate(123, 0), FIXED_POINT_ONE);
    }

    #[test]
    fn compound_rate_one_is_one() {
        for &milliseconds in &[0u64, 1, 1_000, 86_400_000, 31_536_000_000] {
            assert_eq!(
                compound_rate(FIXED_POINT_ONE, milliseconds),
                FIXED_POINT_ONE
            );
        }
    }

    #[test]
    fn compound_rate_one_millisecond_equals_rate() {
        let rate = FIXED_POINT_ONE + 1_000_000_000_000_000_000; // 1.001 in fixed-point
        assert_eq!(compound_rate(rate, 1), rate);
    }

    #[test]
    fn compound_rate_two_milliseconds_squares_rate() {
        // Pick a rate where rate * rate / FIXED_POINT_ONE is easy to verify.
        let rate = FIXED_POINT_ONE + 10u128.pow(25); // 1.01 in fixed-point
        let expected = mul_div(rate, rate, FIXED_POINT_ONE);
        assert_eq!(compound_rate(rate, 2), expected);
    }

    #[test]
    fn compound_rate_growth_is_monotonic_above_one() {
        let rate = FIXED_POINT_ONE + 10u128.pow(25); // 1.01 in fixed-point
        let mut prev = FIXED_POINT_ONE;
        for milliseconds in 0..20u64 {
            let now = compound_rate(rate, milliseconds);
            assert!(
                now >= prev,
                "compound_rate not monotonic: {milliseconds}ms -> {now} < {prev}"
            );
            prev = now;
        }
    }

    #[test]
    fn compound_rate_decay_below_one() {
        // 0.99 in fixed-point (i.e. rate < 1).
        let rate = FIXED_POINT_ONE - 10u128.pow(25);
        // After many milliseconds, should be strictly less than FIXED_POINT_ONE.
        let result = compound_rate(rate, 100);
        assert!(result < FIXED_POINT_ONE);
        assert!(result > 0);
    }

    #[test]
    fn maximum_compounding_window_is_seven_days() {
        assert_eq!(
            MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS,
            7 * 24 * 60 * 60 * 1_000
        );
    }

    #[test]
    fn current_accumulated_rate_zero_elapsed_returns_anchor() {
        let anchor = FIXED_POINT_ONE * 12345 / 10000; // 1.2345
        assert_eq!(
            compute_current_accumulated_rate(anchor, FIXED_POINT_ONE + 10u128.pow(20), 100, 100),
            anchor,
        );
    }

    #[test]
    fn current_accumulated_rate_no_drift_returns_anchor() {
        let anchor = FIXED_POINT_ONE * 12345 / 10000;
        for &(last_accrued_at, now) in &[
            (0u64, 60u64),
            (1_000, 86_400),
            (1_700_000_000, 1_700_000_000 + 31_536_000),
        ] {
            assert_eq!(
                compute_current_accumulated_rate(anchor, FIXED_POINT_ONE, last_accrued_at, now),
                anchor,
                "no-drift at (last_accrued_at={last_accrued_at}, now={now}) should return anchor",
            );
        }
    }

    #[test]
    fn current_accumulated_rate_now_before_last_accrued_returns_anchor() {
        let anchor = FIXED_POINT_ONE;
        // `now < last_accrued_at` saturates the elapsed window to 0, so the
        // projection collapses to the anchor.
        assert_eq!(
            compute_current_accumulated_rate(anchor, FIXED_POINT_ONE * 2, 1_000_000, 100),
            anchor,
        );
    }

    #[test]
    fn current_accumulated_rate_one_millisecond_equals_compound_factor() {
        let anchor = FIXED_POINT_ONE;
        let rate = FIXED_POINT_ONE + 10u128.pow(20); // 1.0000001
        let projected = compute_current_accumulated_rate(anchor, rate, 0, 1);
        // With anchor = FIXED_POINT_ONE, current at 1 ms = anchor * rate / FIXED_POINT_ONE = rate.
        assert_eq!(projected, rate);
    }

    #[test]
    fn current_accumulated_rate_growth_is_monotonic() {
        let anchor = FIXED_POINT_ONE;
        let rate = FIXED_POINT_ONE + 10u128.pow(20);
        let mut prev = anchor;
        for millis in 0..30u64 {
            let now = compute_current_accumulated_rate(anchor, rate, 0, millis);
            assert!(now >= prev, "regression at millis={millis}");
            prev = now;
        }
    }

    #[test]
    fn current_accumulated_rate_clamps_elapsed_to_maximum_window() {
        let anchor = FIXED_POINT_ONE;
        // A realistic ~5% annual rate: 1 + 1.5e-12 per millisecond.
        let rate = FIXED_POINT_ONE + 1_500_000_000_000_000;
        let at_window = compute_current_accumulated_rate(
            anchor,
            rate,
            0,
            MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS,
        );
        // Anything past the window projects to exactly the same value — accrual
        // pauses rather than compounding an unbounded exponent.
        for &now in &[
            MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS + 1,
            MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS * 1_000,
            u64::MAX,
        ] {
            assert_eq!(
                compute_current_accumulated_rate(anchor, rate, 0, now),
                at_window,
                "elapsed window not clamped at now={now}",
            );
        }
        assert!(at_window > anchor);
    }

    #[test]
    fn current_redemption_price_zero_elapsed_returns_anchor() {
        let anchor = FIXED_POINT_ONE / 2;
        assert_eq!(
            compute_current_redemption_price(anchor, FIXED_POINT_ONE + 10u128.pow(20), 100, 100),
            anchor,
        );
    }

    #[test]
    fn current_redemption_price_decay_below_one_shrinks_anchor() {
        let anchor = FIXED_POINT_ONE / 2;
        let rate = FIXED_POINT_ONE - 10u128.pow(20); // < 1
        let projected = compute_current_redemption_price(anchor, rate, 0, 100);
        assert!(projected < anchor);
        assert!(projected > 0);
    }

    #[test]
    fn current_redemption_price_growth_above_one_grows_anchor() {
        let anchor = FIXED_POINT_ONE / 2;
        let rate = FIXED_POINT_ONE + 10u128.pow(20); // > 1
        let projected = compute_current_redemption_price(anchor, rate, 0, 100);
        assert!(projected > anchor);
    }

    #[test]
    fn current_redemption_price_clamps_elapsed_to_maximum_window() {
        let anchor = FIXED_POINT_ONE;
        let rate = FIXED_POINT_ONE - 1_500_000_000_000_000; // < 1, decaying
        let at_window = compute_current_redemption_price(
            anchor,
            rate,
            0,
            MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS,
        );
        assert_eq!(
            compute_current_redemption_price(anchor, rate, 0, u64::MAX),
            at_window,
        );
        assert!(at_window < anchor);
    }

    /// The `u128` and `U512` projections must not disagree anywhere the `u128`
    /// one can represent the answer.
    #[test]
    fn wide_projections_agree_with_the_narrow_ones_in_range() {
        let anchor = FIXED_POINT_ONE / 2;
        for &rate in &[
            FIXED_POINT_ONE,
            FIXED_POINT_ONE + 10u128.pow(20),
            FIXED_POINT_ONE - 10u128.pow(20),
        ] {
            for &elapsed in &[0u64, 1, 1_000, 86_400_000] {
                assert_eq!(
                    compute_current_redemption_price_wide(anchor, rate, 0, elapsed),
                    U512::from(compute_current_redemption_price(anchor, rate, 0, elapsed)),
                    "price mismatch at rate={rate}, elapsed={elapsed}",
                );
                assert_eq!(
                    compute_current_accumulated_rate_wide(anchor, rate, 0, elapsed),
                    U512::from(compute_current_accumulated_rate(anchor, rate, 0, elapsed)),
                    "accumulator mismatch at rate={rate}, elapsed={elapsed}",
                );
            }
        }
    }

    /// Regression for the review finding: the controller's maximum rate projects
    /// a 1.0 anchor past `u128` in 2_700_000 ms. The narrow projection panics
    /// there; the wide one returns the value the §6.2 check needs.
    #[test]
    fn wide_redemption_price_projects_past_u128_without_panicking() {
        let rate = FIXED_POINT_ONE + FIXED_POINT_ONE / 100_000;
        let projected = compute_current_redemption_price_wide(FIXED_POINT_ONE, rate, 0, 2_700_000);
        assert!(projected > U512::from(u128::MAX));
        // e^27 ≈ 5.32e11, so the fixed-point value lands just above 5.3e38.
        assert!(projected < U512::from(u128::MAX) * U512::from(2u8));
    }

    /// Past the point where `U512` runs out, the projection saturates instead of
    /// panicking, and stays far above the largest left-hand side the §6.2 check
    /// can build (`u128::MAX × FIXED_POINT_ONE^3`, about `10^119`).
    #[test]
    fn wide_projection_saturates_above_any_comparable_collateral() {
        let rate = FIXED_POINT_ONE + FIXED_POINT_ONE / 100_000;
        let one = U512::from(FIXED_POINT_ONE);
        let largest_collateral_value = U512::from(u128::MAX) * one * one * one;
        let projected = compute_current_redemption_price_wide(
            FIXED_POINT_ONE,
            rate,
            0,
            MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS,
        );
        assert!(projected > largest_collateral_value);
    }

    #[test]
    fn wide_projection_clamps_elapsed_to_maximum_window() {
        let rate = FIXED_POINT_ONE - 1_500_000_000_000_000;
        let at_window = compute_current_redemption_price_wide(
            FIXED_POINT_ONE,
            rate,
            0,
            MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS,
        );
        assert_eq!(
            compute_current_redemption_price_wide(FIXED_POINT_ONE, rate, 0, u64::MAX),
            at_window,
        );
    }

    #[test]
    fn wide_projection_of_a_decaying_rate_reaches_zero() {
        let rate = FIXED_POINT_ONE - FIXED_POINT_ONE / 100_000;
        assert!(
            compute_current_redemption_price_wide(FIXED_POINT_ONE, rate, 0, 7_000_000).is_zero()
        );
    }
}
