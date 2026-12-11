use lee_core::account::Actor;
use serde_json::{json, Value};
use stablecoin_core::{
    bound_redemption_price,
    math::{compute_current_redemption_price_wide, oracle_price_to_fixed_point},
    run_controller_tick, INTEGRAL_CLAMP, RATE_DELTA_CLAMP,
};
use twap_oracle_core::{OraclePrice, OracleState};

use super::{
    decode::engine, parse_stablecoin_program_id, projection::clock_timestamp,
    RedemptionRateUpdateQuoteRequest, StablecoinApiError, StablecoinResult,
};

pub fn redemption_rate_update_quote(request: RedemptionRateUpdateQuoteRequest) -> StablecoinResult {
    let stablecoin_program_id = parse_stablecoin_program_id(&request.stablecoin_program_id)?;
    let stablecoin_core::Engine {
        parameters,
        redemption,
        ..
    } = engine(stablecoin_program_id, &request.engine)?;
    let oracle = usable_market_price_oracle(&request.market_price_oracle, &parameters)?;
    let now = clock_timestamp(&request.clock)?;

    let elapsed_milliseconds = now.saturating_sub(redemption.last_updated_at);
    // Mirrors the program's re-anchor: a U512 projection clamped into the §8 bounds.
    let current_redemption_price = bound_redemption_price(compute_current_redemption_price_wide(
        redemption.redemption_price_at_last_update,
        redemption.redemption_rate_per_millisecond,
        redemption.last_updated_at,
        now,
    ));

    let mut errors = Vec::new();
    match &oracle {
        // The bound oracle has no usable observation yet (spec §3.2): the
        // controller waits, exactly as the program's update panics.
        None => errors.push(blocker("oracle_unavailable", json!({}))),
        Some(oracle) => {
            match now.checked_sub(oracle.timestamp) {
                None => errors.push(blocker(
                    "oracle_future",
                    json!({
                        "clockTimestamp": now.to_string(),
                        "oracleTimestamp": oracle.timestamp.to_string(),
                    }),
                )),
                Some(age) if age > parameters.maximum_oracle_price_age_milliseconds => {
                    errors.push(blocker(
                        "oracle_stale",
                        json!({
                            "oracleAgeMilliseconds": age.to_string(),
                            "maximumOraclePriceAgeMilliseconds":
                                parameters.maximum_oracle_price_age_milliseconds.to_string(),
                        }),
                    ));
                }
                Some(_) => {}
            }
            if oracle.price == 0 {
                errors.push(blocker("oracle_price_zero", json!({"marketPrice": "0"})));
            }
        }
    }
    if elapsed_milliseconds < parameters.minimum_milliseconds_between_rate_updates {
        errors.push(blocker(
            "rate_update_too_soon",
            json!({
                "elapsedMilliseconds": elapsed_milliseconds.to_string(),
                "minimumMillisecondsBetweenRateUpdates":
                    parameters.minimum_milliseconds_between_rate_updates.to_string(),
            }),
        ));
    }

    let can_submit = errors.is_empty();
    // `can_submit` implies a usable oracle; there is no unusable-oracle path here.
    let (next_rate, next_integral) = if let (true, Some(oracle)) = (can_submit, &oracle) {
        // The oracle publishes Q64.64; the controller compares on the fixed-point scale.
        let output = run_controller_tick(
            current_redemption_price,
            oracle_price_to_fixed_point(oracle.price),
            redemption.controller_integral_term,
            parameters.controller_proportional_gain,
            parameters.controller_integral_gain,
            elapsed_milliseconds,
        );
        (
            Value::String(output.redemption_rate_per_millisecond.to_string()),
            Value::String(output.controller_integral_term.to_string()),
        )
    } else {
        (Value::Null, Value::Null)
    };

    Ok(json!({
        "canSubmit": can_submit,
        "code": if can_submit { "ready" } else { "blocked" },
        "currentRedemptionPrice": current_redemption_price.to_string(),
        "marketPrice": oracle.map_or(Value::Null, |oracle| {
            Value::String(oracle_price_to_fixed_point(oracle.price).to_string())
        }),
        "elapsedMilliseconds": elapsed_milliseconds.to_string(),
        "nextRedemptionRatePerMillisecond": next_rate,
        "nextControllerIntegralTerm": next_integral,
        "clampMetadata": {
            "integralMinimum": (-INTEGRAL_CLAMP).to_string(),
            "integralMaximum": INTEGRAL_CLAMP.to_string(),
            "rateDeltaMinimum": (-RATE_DELTA_CLAMP).to_string(),
            "rateDeltaMaximum": RATE_DELTA_CLAMP.to_string(),
        },
        "errors": errors,
        "warnings": [],
    }))
}

/// The bound oracle's observation, or `None` when it has none the program would
/// use — mirrors the program's `read_oracle`.
///
/// A read of a different account is still an error. An account that does not
/// exist yet (bound before the market exists, spec §3.2), does not decode, or
/// quotes another pair reads as `None`.
pub(super) fn usable_market_price_oracle(
    read: &crate::AccountRead,
    parameters: &stablecoin_core::ProtocolParameters,
) -> Result<Option<OraclePrice>, StablecoinApiError> {
    let bytes = read.state(Actor::new(
        parameters.market_price_oracle_id,
        parameters.market_price_oracle_program_id,
    ))?;
    Ok(match borsh::from_slice(&bytes) {
        Ok(OracleState::Price(price))
            if price.base_asset == parameters.stablecoin_definition_id
                && price.quote_asset == parameters.collateral_definition_id =>
        {
            Some(price)
        }
        _ => None,
    })
}

/// An oracle may be bound before launch. Check an existing TWAP price against the intended pair.
pub(super) fn check_oracle(
    read: &crate::AccountRead,
    actor: Actor,
    base: lee_core::account::AccountId,
    quote: lee_core::account::AccountId,
) -> Result<(), StablecoinApiError> {
    let bytes = read.state(actor)?;
    if bytes.is_empty() {
        return Ok(());
    }
    match borsh::from_slice(&bytes) {
        Ok(OracleState::Price(price)) if price.base_asset == base && price.quote_asset == quote => {
            Ok(())
        }
        Ok(OracleState::Price(_)) => Err(StablecoinApiError::new("oracle_asset_mismatch")),
        _ => Err(StablecoinApiError::new("invalid_market_price_oracle")),
    }
}

fn blocker(code: &'static str, details: Value) -> Value {
    json!({
        "code": code,
        "recoverable": true,
        "blockingFields": [],
        "details": details,
    })
}

#[cfg(test)]
mod tests {
    use lee_core::account::AccountId;
    use stablecoin_core::{
        math::{FIXED_POINT_ONE, MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS},
        ProtocolParameters, RedemptionPriceState,
    };

    use super::*;
    use crate::{
        account::account_id_hex,
        api::test_support::{clock, engine, engine_read, id, read, ORACLE, PROGRAM, TOKEN},
        AccountRead,
    };
    fn parameters(oracle_id: AccountId) -> ProtocolParameters {
        ProtocolParameters {
            token_program_id: TOKEN,
            minimum_debt_amount: 1,
            debt_ceiling: u128::MAX,
            admin_account_id: id(1),
            freeze_authority_account_id: id(2),
            stablecoin_definition_id: id(3),
            collateral_definition_id: id(4),
            market_price_oracle_id: oracle_id,
            market_price_oracle_program_id: ORACLE,
            stability_fee_per_millisecond: FIXED_POINT_ONE,
            controller_proportional_gain: FIXED_POINT_ONE as i128,
            controller_integral_gain: 0,
            minimum_collateralization_ratio: FIXED_POINT_ONE,
            minimum_milliseconds_between_rate_updates: 1,
            maximum_oracle_price_age_milliseconds: 1,
            is_frozen: false,
        }
    }

    fn redemption(price: u128, integral: i128, last_updated_at: u64) -> RedemptionPriceState {
        RedemptionPriceState {
            redemption_price_at_last_update: price,
            redemption_rate_per_millisecond: FIXED_POINT_ONE,
            controller_integral_term: integral,
            last_updated_at,
        }
    }

    fn oracle(oracle_id: AccountId, price: u128, timestamp: u64) -> AccountRead {
        read(
            Actor::new(oracle_id, ORACLE),
            OracleState::Price(OraclePrice {
                base_asset: id(3),
                quote_asset: id(4),
                price,
                timestamp,
                source_id: id(10),
                confidence_interval: 0,
            })
            .encode(),
        )
    }
    fn request(
        params: &ProtocolParameters,
        redemption: &RedemptionPriceState,
        oracle: &AccountRead,
        now: u64,
    ) -> RedemptionRateUpdateQuoteRequest {
        let mut e = engine();
        e.parameters = params.clone();
        e.redemption = redemption.clone();
        RedemptionRateUpdateQuoteRequest {
            stablecoin_program_id: account_id_hex(PROGRAM),
            engine: engine_read(e),
            market_price_oracle: oracle.clone(),
            clock: clock(now),
        }
    }
    fn value(request: RedemptionRateUpdateQuoteRequest) -> Value {
        redemption_rate_update_quote(request).expect("quote succeeds")
    }

    #[test]
    fn ready_quotes_match_controller_for_all_error_and_gain_modes() {
        let oracle_id = id(5);
        let cases = [
            (
                FIXED_POINT_ONE * 2,
                FIXED_POINT_ONE,
                0,
                FIXED_POINT_ONE as i128,
                0,
                10,
            ),
            (
                FIXED_POINT_ONE,
                FIXED_POINT_ONE,
                0,
                FIXED_POINT_ONE as i128,
                0,
                10,
            ),
            (
                FIXED_POINT_ONE,
                FIXED_POINT_ONE * 2,
                0,
                FIXED_POINT_ONE as i128,
                0,
                10,
            ),
            (
                FIXED_POINT_ONE * 2,
                FIXED_POINT_ONE,
                17,
                (FIXED_POINT_ONE / 10) as i128,
                (FIXED_POINT_ONE / 100) as i128,
                10,
            ),
            (
                FIXED_POINT_ONE,
                FIXED_POINT_ONE,
                INTEGRAL_CLAMP / 4,
                0,
                FIXED_POINT_ONE as i128,
                10,
            ),
        ];

        for (price, market_price, integral, proportional_gain, integral_gain, elapsed) in cases {
            let mut params = parameters(oracle_id);
            params.controller_proportional_gain = proportional_gain;
            params.controller_integral_gain = integral_gain;
            let state = redemption(price, integral, 100);
            let observation = oracle(oracle_id, market_price, 100 + elapsed);
            let quoted = value(request(&params, &state, &observation, 100 + elapsed));
            let expected = run_controller_tick(
                price,
                oracle_price_to_fixed_point(market_price),
                integral,
                proportional_gain,
                integral_gain,
                elapsed,
            );

            assert_eq!(quoted["canSubmit"], true);
            assert_eq!(quoted["code"], "ready");
            assert_eq!(quoted["currentRedemptionPrice"], price.to_string());
            assert_eq!(
                quoted["marketPrice"],
                oracle_price_to_fixed_point(market_price).to_string()
            );
            assert_eq!(quoted["elapsedMilliseconds"], elapsed.to_string());
            assert_eq!(
                quoted["nextRedemptionRatePerMillisecond"],
                expected.redemption_rate_per_millisecond.to_string()
            );
            assert_eq!(
                quoted["nextControllerIntegralTerm"],
                expected.controller_integral_term.to_string()
            );
            assert_eq!(quoted["errors"], json!([]));
            assert_eq!(quoted["warnings"], json!([]));
        }
    }

    #[test]
    fn quotes_match_both_integral_and_rate_clamps_and_bounded_extremes() {
        let oracle_id = id(5);
        let cases = [
            (
                FIXED_POINT_ONE * 2,
                FIXED_POINT_ONE,
                0,
                0,
                FIXED_POINT_ONE as i128,
                1_000_001,
            ),
            (
                FIXED_POINT_ONE,
                FIXED_POINT_ONE * 2,
                0,
                0,
                FIXED_POINT_ONE as i128,
                1_000_001,
            ),
            (
                FIXED_POINT_ONE * 2,
                FIXED_POINT_ONE,
                0,
                (FIXED_POINT_ONE as i128) * 1_000,
                0,
                1,
            ),
            (
                FIXED_POINT_ONE,
                FIXED_POINT_ONE * 2,
                0,
                (FIXED_POINT_ONE as i128) * 1_000,
                0,
                1,
            ),
            (
                u128::MAX / 2,
                1,
                INTEGRAL_CLAMP,
                (FIXED_POINT_ONE as i128) * 1_000,
                FIXED_POINT_ONE as i128,
                MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS,
            ),
        ];

        for (price, market_price, integral, proportional_gain, integral_gain, elapsed) in cases {
            let mut params = parameters(oracle_id);
            params.controller_proportional_gain = proportional_gain;
            params.controller_integral_gain = integral_gain;
            params.maximum_oracle_price_age_milliseconds = elapsed;
            let state = redemption(price, integral, 0);
            let observation = oracle(oracle_id, market_price, elapsed);
            let quoted = value(request(&params, &state, &observation, elapsed));
            let expected = run_controller_tick(
                price,
                oracle_price_to_fixed_point(market_price),
                integral,
                proportional_gain,
                integral_gain,
                elapsed,
            );

            assert_eq!(
                quoted["nextRedemptionRatePerMillisecond"],
                expected.redemption_rate_per_millisecond.to_string()
            );
            assert_eq!(
                quoted["nextControllerIntegralTerm"],
                expected.controller_integral_term.to_string()
            );
        }
    }

    #[test]
    fn quote_uses_raw_elapsed_for_controller_after_clamped_price_projection() {
        let oracle_id = id(5);
        let elapsed = MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS + 123;
        let mut params = parameters(oracle_id);
        params.controller_proportional_gain = 0;
        params.controller_integral_gain = FIXED_POINT_ONE as i128;
        let price = FIXED_POINT_ONE + 1;
        let state = redemption(price, 0, 0);
        // 1.0 in the oracle's Q64.64 encoding.
        let observation = oracle(oracle_id, 1 << 64, elapsed);

        let quoted = value(request(&params, &state, &observation, elapsed));
        let expected = run_controller_tick(
            price,
            FIXED_POINT_ONE,
            0,
            0,
            FIXED_POINT_ONE as i128,
            elapsed,
        );

        assert_eq!(quoted["elapsedMilliseconds"], elapsed.to_string());
        assert_eq!(
            quoted["nextControllerIntegralTerm"],
            expected.controller_integral_term.to_string()
        );
        assert_ne!(
            quoted["nextControllerIntegralTerm"],
            MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS.to_string()
        );
    }

    #[test]
    fn gate_boundaries_and_combined_blockers_match_host_order() {
        let oracle_id = id(5);
        let mut params = parameters(oracle_id);
        params.minimum_milliseconds_between_rate_updates = 10;
        params.maximum_oracle_price_age_milliseconds = 20;

        let exact_state = redemption(FIXED_POINT_ONE, 0, 90);
        let exact_observation = oracle(oracle_id, FIXED_POINT_ONE, 80);
        assert_eq!(
            value(request(&params, &exact_state, &exact_observation, 100))["canSubmit"],
            true
        );

        let early = redemption(FIXED_POINT_ONE, 0, 91);
        let early_quote = value(request(&params, &early, &exact_observation, 100));
        assert_eq!(early_quote["errors"][0]["code"], "rate_update_too_soon");
        assert_eq!(
            early_quote["errors"][0]["details"],
            json!({
                "elapsedMilliseconds": "9",
                "minimumMillisecondsBetweenRateUpdates": "10",
            })
        );

        let stale = oracle(oracle_id, FIXED_POINT_ONE, 79);
        let stale_quote = value(request(&params, &exact_state, &stale, 100));
        assert_eq!(stale_quote["errors"][0]["code"], "oracle_stale");
        assert_eq!(
            stale_quote["errors"][0]["details"],
            json!({
                "oracleAgeMilliseconds": "21",
                "maximumOraclePriceAgeMilliseconds": "20",
            })
        );

        let zero = oracle(oracle_id, 0, 100);
        let zero_quote = value(request(&params, &exact_state, &zero, 100));
        assert_eq!(zero_quote["errors"][0]["code"], "oracle_price_zero");
        assert_eq!(
            zero_quote["errors"][0]["details"],
            json!({"marketPrice": "0"})
        );

        let combined = oracle(oracle_id, 0, 79);
        let combined_quote = value(request(&params, &early, &combined, 100));
        assert_eq!(combined_quote["canSubmit"], false);
        assert_eq!(combined_quote["code"], "blocked");
        assert_eq!(
            combined_quote["errors"]
                .as_array()
                .expect("errors are an array")
                .iter()
                .map(|error| error["code"].as_str().expect("code is a string"))
                .collect::<Vec<_>>(),
            vec!["oracle_stale", "oracle_price_zero", "rate_update_too_soon"]
        );
        for error in combined_quote["errors"]
            .as_array()
            .expect("errors are an array")
        {
            assert_eq!(error["recoverable"], true);
            assert_eq!(error["blockingFields"], json!([]));
        }
        assert!(combined_quote["nextRedemptionRatePerMillisecond"].is_null());
        assert!(combined_quote["nextControllerIntegralTerm"].is_null());
    }

    #[test]
    fn future_global_timestamps_still_saturate_and_frozen_state_does_not_block() {
        let oracle_id = id(5);
        let params = parameters(oracle_id);
        let future_state = redemption(FIXED_POINT_ONE, 0, 200);
        let current_observation = oracle(oracle_id, FIXED_POINT_ONE, 100);
        let inverted = value(request(&params, &future_state, &current_observation, 100));
        assert_eq!(inverted["elapsedMilliseconds"], "0");
        assert_eq!(
            inverted["currentRedemptionPrice"],
            FIXED_POINT_ONE.to_string()
        );
        assert_eq!(
            inverted["errors"]
                .as_array()
                .expect("errors are an array")
                .len(),
            1
        );
        assert_eq!(inverted["errors"][0]["code"], "rate_update_too_soon");

        let mut frozen = params;
        frozen.is_frozen = true;
        let due_state = redemption(FIXED_POINT_ONE, 0, 99);
        let current_observation = oracle(oracle_id, FIXED_POINT_ONE, 100);
        assert_eq!(
            value(request(&frozen, &due_state, &current_observation, 100))["canSubmit"],
            true
        );
    }

    #[test]
    fn future_observations_block_without_controller_outputs_or_stale_classification() {
        let oracle_id = id(5);
        let params = parameters(oracle_id);
        let state = redemption(FIXED_POINT_ONE, 0, 0);
        for now in [0, 100] {
            for timestamp in [now + 1, u64::MAX] {
                let observation = oracle(oracle_id, 1 << 64, timestamp);
                let quoted = value(request(&params, &state, &observation, now));
                assert_eq!(quoted["canSubmit"], false);
                assert_eq!(quoted["code"], "blocked");
                assert_eq!(
                    quoted["errors"][0],
                    json!({
                        "code": "oracle_future",
                        "recoverable": true,
                        "blockingFields": [],
                        "details": {
                            "clockTimestamp": now.to_string(),
                            "oracleTimestamp": timestamp.to_string(),
                        },
                    })
                );
                let errors = quoted["errors"].as_array().expect("errors are an array");
                if now == 0 {
                    assert_eq!(errors.len(), 2);
                    assert_eq!(errors[1]["code"], "rate_update_too_soon");
                } else {
                    assert_eq!(errors.len(), 1);
                }
                assert!(quoted["nextRedemptionRatePerMillisecond"].is_null());
                assert!(quoted["nextControllerIntegralTerm"].is_null());
            }
            let current = oracle(oracle_id, 1 << 64, now);
            assert_eq!(
                value(request(&params, &state, &current, now))["canSubmit"],
                now != 0
            );
        }
    }

    #[test]
    fn future_zero_price_and_too_soon_blockers_keep_deterministic_order() {
        let oracle_id = id(5);
        let params = parameters(oracle_id);
        let state = redemption(FIXED_POINT_ONE, 0, 100);
        let observation = oracle(oracle_id, 0, 101);
        let quoted = value(request(&params, &state, &observation, 100));
        let codes: Vec<_> = quoted["errors"]
            .as_array()
            .expect("errors are an array")
            .iter()
            .map(|error| error["code"].as_str().expect("code is a string"))
            .collect();
        assert_eq!(
            codes,
            ["oracle_future", "oracle_price_zero", "rate_update_too_soon"]
        );
        assert_eq!(quoted["canSubmit"], false);
        assert!(quoted["nextRedemptionRatePerMillisecond"].is_null());
        assert!(quoted["nextControllerIntegralTerm"].is_null());
    }

    #[test]
    fn response_preserves_exact_clamp_strings() {
        let oracle_id = id(5);
        let params = parameters(oracle_id);
        let state = redemption(FIXED_POINT_ONE, 0, 0);
        let observation = oracle(oracle_id, FIXED_POINT_ONE, 1);
        let quoted = value(request(&params, &state, &observation, 1));

        assert_eq!(
            quoted["clampMetadata"],
            json!({
                "integralMinimum": (-INTEGRAL_CLAMP).to_string(),
                "integralMaximum": INTEGRAL_CLAMP.to_string(),
                "rateDeltaMinimum": (-RATE_DELTA_CLAMP).to_string(),
                "rateDeltaMaximum": RATE_DELTA_CLAMP.to_string(),
            })
        );
        for key in [
            "currentRedemptionPrice",
            "marketPrice",
            "elapsedMilliseconds",
            "nextRedemptionRatePerMillisecond",
            "nextControllerIntegralTerm",
        ] {
            assert!(quoted[key].is_string(), "{key} must remain an exact string");
        }
    }
}
