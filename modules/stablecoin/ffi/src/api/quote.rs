use std::num::NonZeroU128;

use lee_core::account::{AccountId, Actor};
use serde_json::{json, Value};
use stablecoin_core::{
    bound_redemption_price,
    math::{
        compute_current_redemption_price_wide, inverse_oracle_price_to_fixed_point,
        oracle_price_to_fixed_point,
    },
    run_controller_tick, ProtocolParameters, INTEGRAL_CLAMP, RATE_DELTA_CLAMP,
};
use twap_oracle_core::OracleState;

use super::{
    decode::engine, parse_stablecoin_program_id as parse_program_id, projection::clock_timestamp,
    RedemptionRateUpdateQuoteRequest, StablecoinApiError, StablecoinResult,
};

pub fn redemption_rate_update_quote(request: RedemptionRateUpdateQuoteRequest) -> StablecoinResult {
    let stablecoin_program_id = parse_program_id(&request.stablecoin_program_id)?;
    let stablecoin_core::Engine {
        parameters,
        redemption,
        ..
    } = engine(stablecoin_program_id, &request.engine)?;
    let oracle = MarketPriceOracle::bound(
        &request.market_price_oracle,
        &parameters,
        request.twap_oracle_program_id.as_deref(),
    )?;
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
    let mut warnings = Vec::new();
    let market_price = match oracle {
        MarketPriceOracle::Absent | MarketPriceOracle::WrongPair | MarketPriceOracle::NonPrice => {
            errors.push(blocker("oracle_unavailable", json!({})));
            None
        }
        MarketPriceOracle::Opaque => {
            warnings.push(json!({"code": "oracle_quote_unavailable"}));
            None
        }
        MarketPriceOracle::Price { price, timestamp } => {
            match now.checked_sub(timestamp) {
                None => errors.push(blocker(
                    "oracle_future",
                    json!({
                        "clockTimestamp": now.to_string(),
                        "oracleTimestamp": timestamp.to_string(),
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
            if price == 0 {
                errors.push(blocker("oracle_price_zero", json!({"marketPrice": "0"})));
            }
            Some(price)
        }
    };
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
    let (next_rate, next_integral) = if let (true, Some(price)) = (can_submit, market_price) {
        let output = run_controller_tick(
            current_redemption_price,
            price,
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
        "code": match (can_submit, market_price) {
            (false, _) => "blocked",
            (true, None) => "oracle_quote_unavailable",
            (true, Some(_)) => "ready",
        },
        "currentRedemptionPrice": current_redemption_price.to_string(),
        "marketPrice": market_price.map(|price| price.to_string()),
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
        "warnings": warnings,
    }))
}

pub(super) enum MarketPriceOracle {
    Absent,
    WrongPair,
    NonPrice,
    // Custom producers can answer ReadPrice with arbitrary storage or no state at all.
    Opaque,
    // Fixed-point collateral per stablecoin, in the controller's units.
    Price { price: u128, timestamp: u64 },
}

impl MarketPriceOracle {
    pub(super) fn bound(
        read: &crate::AccountRead,
        parameters: &ProtocolParameters,
        twap_program_id: Option<&str>,
    ) -> Result<Self, StablecoinApiError> {
        Self::read(
            read,
            Actor::new(
                parameters.market_price_oracle_id,
                parameters.market_price_oracle_program_id,
            ),
            twap_program_id,
            parameters.stablecoin_definition_id,
            parameters.collateral_definition_id,
        )
    }

    fn read(
        read: &crate::AccountRead,
        actor: Actor,
        twap_program_id: Option<&str>,
        stablecoin: AccountId,
        collateral: AccountId,
    ) -> Result<Self, StablecoinApiError> {
        let twap_program = twap_program_id.map(parse_program_id).transpose()?;
        let bytes = read.state(actor)?;
        // LEZ admits the public account even if the selected program has no actor state.
        if !read.account_exists() {
            return Ok(Self::Absent);
        }
        if Some(actor.program_account_id) != twap_program {
            return Ok(Self::Opaque);
        }
        if bytes.is_empty() {
            return Ok(Self::Absent);
        }
        Ok(match borsh::from_slice(&bytes) {
            Ok(OracleState::Price(quote)) => {
                let pair = (quote.base_asset, quote.quote_asset);
                let price = if pair == (stablecoin, collateral) {
                    oracle_price_to_fixed_point(quote.price)
                } else if pair == (collateral, stablecoin) {
                    NonZeroU128::new(quote.price).map_or(0, inverse_oracle_price_to_fixed_point)
                } else {
                    return Ok(Self::WrongPair);
                };
                Self::Price {
                    price,
                    timestamp: quote.timestamp,
                }
            }
            _ => Self::NonPrice,
        })
    }

    pub(super) fn can_consult(&self) -> bool {
        matches!(self, Self::Price { .. } | Self::Opaque)
    }
}

/// An oracle may be bound before launch. Check an existing TWAP price against the intended pair.
pub(super) fn check_oracle(
    read: &crate::AccountRead,
    actor: Actor,
    twap_program_id: Option<&str>,
    stablecoin: AccountId,
    collateral: AccountId,
) -> Result<(), StablecoinApiError> {
    match MarketPriceOracle::read(read, actor, twap_program_id, stablecoin, collateral)? {
        MarketPriceOracle::WrongPair => Err(StablecoinApiError::new("oracle_asset_mismatch")),
        MarketPriceOracle::NonPrice => Err(StablecoinApiError::new("invalid_market_price_oracle")),
        MarketPriceOracle::Absent | MarketPriceOracle::Opaque | MarketPriceOracle::Price { .. } => {
            Ok(())
        }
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
    use stablecoin_core::{
        math::{FIXED_POINT_ONE, MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS},
        ProtocolParameters, RedemptionPriceState,
    };
    use twap_oracle_core::OraclePrice;

    use super::*;
    use crate::{
        account::account_id_hex,
        api::{
            refresh_globals_plan,
            test_support::{clock, engine, engine_read, id, read, ORACLE, PROGRAM, TOKEN},
            update_redemption_rate_plan, RefreshGlobalsPlanRequest,
            UpdateRedemptionRatePlanRequest,
        },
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
        pair_oracle(
            Actor::new(oracle_id, ORACLE),
            id(3),
            id(4),
            price,
            timestamp,
        )
    }

    fn pair_oracle(
        actor: Actor,
        base_asset: AccountId,
        quote_asset: AccountId,
        price: u128,
        timestamp: u64,
    ) -> AccountRead {
        read(
            actor,
            OracleState::Price(OraclePrice {
                base_asset,
                quote_asset,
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
            twap_oracle_program_id: Some(account_id_hex(ORACLE)),
            engine: engine_read(e),
            market_price_oracle: oracle.clone(),
            clock: clock(now),
        }
    }
    fn value(request: RedemptionRateUpdateQuoteRequest) -> Value {
        redemption_rate_update_quote(request).expect("quote succeeds")
    }

    #[test]
    fn reciprocal_prices_bind_and_produce_the_same_controller_update() {
        let mut e = engine();
        e.parameters.controller_proportional_gain = 2;
        let params = &e.parameters;
        let actor = Actor::new(params.market_price_oracle_id, ORACLE);
        let stablecoin = params.stablecoin_definition_id;
        let collateral = params.collateral_definition_id;
        let now = e.redemption.last_updated_at + params.minimum_milliseconds_between_rate_updates;
        let direct = pair_oracle(actor, stablecoin, collateral, 1 << 63, now);
        let inverse = pair_oracle(actor, collateral, stablecoin, 2 << 64, now);
        let twap_program_id = account_id_hex(ORACLE);
        for observation in [&direct, &inverse] {
            check_oracle(
                observation,
                actor,
                Some(&twap_program_id),
                stablecoin,
                collateral,
            )
            .unwrap();
        }
        let direct_quote = value(request(params, &e.redemption, &direct, now));
        let inverse_quote = value(request(params, &e.redemption, &inverse, now));
        assert_eq!(inverse_quote, direct_quote);
        assert_eq!(inverse_quote["canSubmit"], true);
        assert_eq!(
            inverse_quote["marketPrice"],
            (FIXED_POINT_ONE / 2).to_string()
        );
        assert_eq!(
            inverse_quote["nextRedemptionRatePerMillisecond"],
            (FIXED_POINT_ONE + 1).to_string()
        );

        let zero = pair_oracle(actor, collateral, stablecoin, 0, now);
        let zero_quote = value(request(params, &e.redemption, &zero, now));
        assert_eq!(zero_quote["marketPrice"], "0");
        assert_eq!(zero_quote["errors"][0]["code"], "oracle_price_zero");

        for (base, quote) in [(stablecoin, id(9)), (id(9), collateral)] {
            let other = pair_oracle(actor, base, quote, 1 << 64, now);
            assert_eq!(
                check_oracle(
                    &other,
                    actor,
                    Some(&twap_program_id),
                    stablecoin,
                    collateral
                )
                .unwrap_err()
                .code(),
                "oracle_asset_mismatch"
            );
            let blocked = value(request(params, &e.redemption, &other, now));
            assert_eq!(blocked["errors"][0]["code"], "oracle_unavailable");
            assert!(blocked["marketPrice"].is_null());
        }
    }

    #[test]
    fn a_custom_producer_can_use_bytes_that_match_any_twap_layout() {
        use twap_oracle_core::{CurrentTickState, PriceSource};

        let e = engine();
        let params = &e.parameters;
        let actor = Actor::new(params.market_price_oracle_id, ORACLE);
        let stablecoin = params.stablecoin_definition_id;
        let collateral = params.collateral_definition_id;
        let due = e.redemption.last_updated_at + params.minimum_milliseconds_between_rate_updates;
        let other_program = account_id_hex(id(9));
        let tick_state = OracleState::CurrentTick(CurrentTickState {
            source: PriceSource::Key(id(8)),
            tick: 0,
            last_updated: due,
            pending: None,
        })
        .encode();

        for observation in [
            pair_oracle(actor, stablecoin, collateral, 1 << 64, due),
            pair_oracle(actor, id(8), collateral, 0, 0),
            read(actor, tick_state),
        ] {
            for trusted in [None, Some(other_program.as_str())] {
                check_oracle(&observation, actor, trusted, stablecoin, collateral).unwrap();
                let mut req = request(params, &e.redemption, &observation, due);
                req.twap_oracle_program_id = trusted.map(str::to_owned);
                let quoted = value(req);
                assert_eq!(quoted["canSubmit"], true);
                assert_eq!(quoted["code"], "oracle_quote_unavailable");
                assert!(quoted["marketPrice"].is_null());
            }
        }
    }

    #[test]
    fn an_existing_account_can_reply_without_producer_state() {
        let e = engine();
        let params = &e.parameters;
        let actor = Actor::new(params.market_price_oracle_id, ORACLE);
        let due = e.redemption.last_updated_at + params.minimum_milliseconds_between_rate_updates;
        let mut observation = read(actor, vec![]);
        let account = observation.account.as_mut().unwrap();
        account.actor_states.clear();
        account.exists = Some(true);

        let mut req = request(params, &e.redemption, &observation, due);
        req.twap_oracle_program_id = None;
        let quoted = value(req);
        assert_eq!(quoted["canSubmit"], true);
        assert_eq!(quoted["warnings"][0]["code"], "oracle_quote_unavailable");
        assert!(quoted["marketPrice"].is_null());
    }

    #[test]
    fn custom_storage_allows_an_on_chain_price_read_and_keeps_timing_checks() {
        let e = engine();
        let params = &e.parameters;
        let actor = Actor::new(params.market_price_oracle_id, ORACLE);
        let observation = read(actor, vec![0xfe, 2, 3]);
        check_oracle(
            &observation,
            actor,
            None,
            params.stablecoin_definition_id,
            params.collateral_definition_id,
        )
        .unwrap();

        let due = e.redemption.last_updated_at + params.minimum_milliseconds_between_rate_updates;
        for now in [due - 1, due] {
            let mut req = request(params, &e.redemption, &observation, now);
            req.twap_oracle_program_id = None;
            let quoted = value(req.clone());
            assert_eq!(quoted["canSubmit"], now == due);
            assert_eq!(quoted["warnings"][0]["code"], "oracle_quote_unavailable");
            assert_eq!(
                quoted["currentRedemptionPrice"],
                FIXED_POINT_ONE.to_string()
            );
            for key in [
                "marketPrice",
                "nextRedemptionRatePerMillisecond",
                "nextControllerIntegralTerm",
            ] {
                assert!(quoted[key].is_null());
            }
            let plan = update_redemption_rate_plan(UpdateRedemptionRatePlanRequest {
                stablecoin_program_id: req.stablecoin_program_id,
                twap_oracle_program_id: req.twap_oracle_program_id,
                engine: req.engine,
                market_price_oracle: req.market_price_oracle,
                clock: req.clock,
            });
            if now == due {
                assert_eq!(quoted["code"], "oracle_quote_unavailable");
                assert_eq!(quoted["errors"], json!([]));
                assert_eq!(
                    plan.unwrap()["message"],
                    json!(borsh::to_vec(&stablecoin_core::Message::UpdateRedemptionRate).unwrap())
                );
            } else {
                assert_eq!(quoted["code"], "blocked");
                assert_eq!(quoted["errors"][0]["code"], "rate_update_too_soon");
                assert_eq!(plan.unwrap_err().code(), "rate_update_too_soon");
            }
        }
        let plan = refresh_globals_plan(RefreshGlobalsPlanRequest {
            stablecoin_program_id: account_id_hex(PROGRAM),
            twap_oracle_program_id: None,
            engine: engine_read(e),
            market_price_oracle: observation,
        })
        .unwrap();
        assert_eq!(
            plan["message"],
            json!(borsh::to_vec(&stablecoin_core::Message::RefreshGlobals {
                consult_oracle: true
            })
            .unwrap())
        );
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
    fn quote_reports_raw_elapsed_and_clamps_the_controller_window() {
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
        // Error 1 at Ki = 1.0 adds 1 per millisecond, for the window only.
        assert_eq!(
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
