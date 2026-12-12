use alloy_primitives::U512;
use lee_core::account::Actor;
use stablecoin_core::{
    compute_position_vault_pda,
    math::{
        compute_current_accumulated_rate_wide, compute_current_redemption_price_wide,
        try_project_rate_wide, FIXED_POINT_ONE, MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS,
    },
    Engine, Position, ProtocolParameters, RedemptionPriceState, StabilityFeeAccumulator,
    StablecoinState,
};

use super::{position_health, test_support::*, PositionHealthRequest};
use crate::account::account_id_hex;
/// The per-millisecond rate step the controller allowed before the spec §8
/// clamp was tightened. The controller can no longer produce it, but a state
/// written under it must still be handled, so these tests use it.
const LEGACY_RATE_DELTA: u128 = FIXED_POINT_ONE / 100_000;

const START: u64 = 1000;
struct Fixture {
    position: Position,
    parameters: ProtocolParameters,
    accumulator: StabilityFeeAccumulator,
    redemption: RedemptionPriceState,
    now: u64,
}

impl Fixture {
    fn new(collateral: u128, debt: u128) -> Self {
        let e = engine();
        Self {
            position: Position {
                token_program_id: TOKEN,
                collateral_definition_id: id(4),
                collateral_amount: collateral,
                normalized_debt_amount: debt,
                pending_burn: None,
            },
            parameters: e.parameters,
            accumulator: e.fee,
            redemption: e.redemption,
            now: START,
        }
    }

    fn request(&self) -> PositionHealthRequest {
        PositionHealthRequest {
            owner_id: account_id_hex(id(20)),
            position_nonce: (),
            stablecoin_program_id: account_id_hex(PROGRAM),
            position: read(
                Actor::new(id(20), PROGRAM),
                StablecoinState::Position(self.position.clone()).encode(),
            ),
            engine: engine_read(Engine {
                parameters: self.parameters.clone(),
                fee: self.accumulator.clone(),
                redemption: self.redemption.clone(),
                pending: None,
            }),
            clock: clock(self.now),
        }
    }

    fn native_is_healthy(&self) -> bool {
        stablecoin_core::collateralization::collateralization_values(
            self.position.collateral_amount,
            self.position.normalized_debt_amount,
            compute_current_accumulated_rate_wide(
                self.accumulator.accumulated_rate_at_last_accrual,
                self.parameters.stability_fee_per_millisecond,
                self.accumulator.last_accrued_at,
                self.now,
            ),
            compute_current_redemption_price_wide(
                self.redemption.redemption_price_at_last_update,
                self.redemption.redemption_rate_per_millisecond,
                self.redemption.last_updated_at,
                self.now,
            ),
            self.parameters.minimum_collateralization_ratio,
        )
        .is_collateralized()
    }
}

fn error(request: PositionHealthRequest, expected: &str) {
    assert_eq!(
        position_health(request).expect_err("invalid quote").code(),
        expected
    );
}

#[test]
fn health_matches_native_zero_surplus_equality_and_one_below_boundary() {
    for (collateral, debt, healthy) in [
        (0, 0, true),
        (1_000, 100, true),
        (110, 100, true),
        (109, 100, false),
    ] {
        let fixture = Fixture::new(collateral, debt);
        let quote = position_health(fixture.request()).expect("quote");
        assert_eq!(quote["isCollateralized"], healthy);
        assert_eq!(fixture.native_is_healthy(), healthy);
        assert_eq!(
            quote["collateralValue"],
            (U512::from(collateral) * U512::from(FIXED_POINT_ONE).pow(U512::from(3))).to_string()
        );
        assert_eq!(quote["requirementSaturated"], false);
    }
}

#[test]
fn fractional_debt_display_rounding_never_changes_health() {
    let mut fixture = Fixture::new(2, 1);
    fixture.accumulator.accumulated_rate_at_last_accrual = FIXED_POINT_ONE * 19 / 10;
    let quote = position_health(fixture.request()).expect("quote");
    assert_eq!(quote["nominalDebt"], "1");
    assert_eq!(quote["isCollateralized"], false);
    assert!(!fixture.native_is_healthy());
    // The old floor-first comparison would report 2 >= 1 * 1.1 as healthy.
    assert_eq!(
        quote["requiredCollateralValue"],
        (U512::from(FIXED_POINT_ONE * 19 / 10)
            * U512::from(FIXED_POINT_ONE)
            * U512::from(FIXED_POINT_ONE * 11 / 10))
        .to_string()
    );
}

#[test]
fn health_preserves_maximum_fields_and_base58_owner_without_float_values() {
    let fixture = Fixture::new(u128::MAX, u128::MAX);
    let mut request = fixture.request();
    request.owner_id = id(20).to_string();
    let quote = position_health(request).expect("quote");
    assert_eq!(quote["collateralAmount"], u128::MAX.to_string());
    assert_eq!(quote["normalizedDebtAmount"], u128::MAX.to_string());
    assert_eq!(quote["nominalDebt"], u128::MAX.to_string());
    assert_eq!(quote["ownerIdHex"], account_id_hex(id(20)));
    assert_eq!(quote["positionIdHex"], account_id_hex(id(20)));
    assert_eq!(
        quote["vaultIdHex"],
        account_id_hex(compute_position_vault_pda(PROGRAM, id(20)))
    );
    for value in quote.as_object().expect("response object").values() {
        assert!(value.is_string() || value.is_boolean());
    }
}

#[test]
fn health_reads_live_fees_and_allows_exact_projections_above_u128() {
    let mut fixture = Fixture::new(110, 100);
    assert_eq!(
        position_health(fixture.request()).expect("quote")["isCollateralized"],
        true
    );
    fixture.parameters.stability_fee_per_millisecond = FIXED_POINT_ONE + 1_500_000_000_000_000;
    fixture.now = START + 1;
    assert_eq!(
        position_health(fixture.request()).expect("quote")["isCollateralized"],
        false
    );
    assert!(!fixture.native_is_healthy());

    let mut fixture = Fixture::new(u128::MAX, 1);
    fixture.redemption.redemption_price_at_last_update = u128::MAX;
    fixture.redemption.redemption_rate_per_millisecond = FIXED_POINT_ONE + LEGACY_RATE_DELTA;
    fixture.now = START + 1;
    let quote = position_health(fixture.request()).expect("wide projection");
    let price: U512 = quote["currentRedemptionPrice"]
        .as_str()
        .expect("decimal")
        .parse()
        .expect("wide integer");
    assert!(price > U512::from(u128::MAX));
    assert_eq!(quote["isCollateralized"], fixture.native_is_healthy());
}

#[test]
fn saturated_requirement_is_explicit_and_conservatively_unhealthy() {
    let mut fixture = Fixture::new(u128::MAX, 10);
    fixture.redemption.redemption_rate_per_millisecond = FIXED_POINT_ONE + LEGACY_RATE_DELTA;
    fixture.now = START + 18_000_000;
    let quote = position_health(fixture.request())
        .expect("exact wide projection with saturated requirement");
    assert_eq!(quote["requiredCollateralValue"], U512::MAX.to_string());
    assert_eq!(quote["requirementSaturated"], true);
    assert_eq!(quote["isCollateralized"], false);
    assert!(!fixture.native_is_healthy());
}

#[test]
fn health_projection_and_display_overflow_return_stable_errors_without_panics() {
    let mut fixture = Fixture::new(u128::MAX, 10);
    fixture.redemption.redemption_rate_per_millisecond = FIXED_POINT_ONE + LEGACY_RATE_DELTA;
    fixture.now = START + 60_000_000;
    error(fixture.request(), "health_projection_overflow");
    let mut fixture = Fixture::new(u128::MAX, u128::MAX);
    fixture.parameters.stability_fee_per_millisecond = FIXED_POINT_ONE * 2;
    fixture.now = START + 310;
    error(fixture.request(), "health_arithmetic_overflow");
}

#[test]
fn decayed_zero_price_does_not_hide_nominal_debt_display_overflow() {
    let mut fixture = Fixture::new(u128::MAX, u128::MAX);
    fixture.parameters.stablecoin_definition_id =
        stablecoin_core::compute_stablecoin_definition_pda(PROGRAM);
    fixture.parameters.stability_fee_per_millisecond = FIXED_POINT_ONE * 2;
    fixture.redemption.redemption_price_at_last_update = 1;
    fixture.redemption.redemption_rate_per_millisecond = FIXED_POINT_ONE - LEGACY_RATE_DELTA;
    fixture.now = START + 310;
    let accumulator = try_project_rate_wide(
        fixture.accumulator.accumulated_rate_at_last_accrual,
        fixture.parameters.stability_fee_per_millisecond,
        START,
        fixture.now,
    )
    .expect("accumulator projection is exact");
    assert!(U512::from(fixture.position.normalized_debt_amount)
        .checked_mul(accumulator)
        .is_none());
    let price = try_project_rate_wide(
        fixture.redemption.redemption_price_at_last_update,
        fixture.redemption.redemption_rate_per_millisecond,
        START,
        fixture.now,
    )
    .expect("price projection is exact");
    assert_eq!(price, U512::ZERO);
    error(fixture.request(), "health_arithmetic_overflow");
}

#[test]
fn health_clamps_long_gaps_and_saturates_inverted_timestamps_like_the_program() {
    let mut fixture = Fixture::new(110, 100);
    fixture.parameters.stability_fee_per_millisecond = FIXED_POINT_ONE + 1_500_000_000_000_000;
    fixture.now = START - 1;
    assert_eq!(
        position_health(fixture.request()).expect("inverted clock")["currentAccumulatedRate"],
        FIXED_POINT_ONE.to_string()
    );
    fixture.now = START + MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS;
    let at_clamp = position_health(fixture.request()).expect("clamp");
    fixture.now += 1;
    let beyond = position_health(fixture.request()).expect("clamp");
    assert_eq!(
        at_clamp["currentAccumulatedRate"],
        beyond["currentAccumulatedRate"]
    );
    assert_eq!(beyond["isCollateralized"], fixture.native_is_healthy());
    assert_eq!(
        try_project_rate_wide(
            FIXED_POINT_ONE,
            fixture.parameters.stability_fee_per_millisecond,
            START,
            fixture.now
        ),
        Some(compute_current_accumulated_rate_wide(
            FIXED_POINT_ONE,
            fixture.parameters.stability_fee_per_millisecond,
            START,
            fixture.now
        ))
    );
}
