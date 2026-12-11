use borsh::from_slice;
use clock_core::{clock_actor, ClockAccountData};
use serde_json::json;
use stablecoin_core::math::{compute_current_accumulated_rate, compute_current_redemption_price};

use super::{
    decode::engine, parse_stablecoin_program_id, CurrentGlobalStateRequest, StablecoinApiError,
    StablecoinResult,
};

pub fn current_global_state(request: CurrentGlobalStateRequest) -> StablecoinResult {
    let stablecoin_program_id = parse_stablecoin_program_id(&request.stablecoin_program_id)?;
    let stablecoin_core::Engine {
        parameters,
        fee: accumulator,
        redemption,
        ..
    } = engine(stablecoin_program_id, &request.engine)?;
    let projected_at = clock_timestamp(&request.clock)?;

    let current_accumulated_rate = compute_current_accumulated_rate(
        accumulator.accumulated_rate_at_last_accrual,
        parameters.stability_fee_per_millisecond,
        accumulator.last_accrued_at,
        projected_at,
    );
    let current_redemption_price = compute_current_redemption_price(
        redemption.redemption_price_at_last_update,
        redemption.redemption_rate_per_millisecond,
        redemption.last_updated_at,
        projected_at,
    );

    Ok(json!({
        "minimumDebtAmount": parameters.minimum_debt_amount.to_string(),
        "debtCeiling": parameters.debt_ceiling.to_string(),
        "totalNormalizedDebtAmount": accumulator.total_normalized_debt.to_string(),
        "accumulatedRateAtLastAccrual":
            accumulator.accumulated_rate_at_last_accrual.to_string(),
        "lastAccruedAt": accumulator.last_accrued_at.to_string(),
        "redemptionPriceAtLastUpdate": redemption.redemption_price_at_last_update.to_string(),
        "lastUpdatedAt": redemption.last_updated_at.to_string(),
        "currentAccumulatedRate": current_accumulated_rate.to_string(),
        "currentRedemptionPrice": current_redemption_price.to_string(),
        "projectedAt": projected_at.to_string(),
    }))
}

pub(super) fn clock_timestamp(read: &crate::AccountRead) -> Result<u64, StablecoinApiError> {
    let clock = from_slice::<ClockAccountData>(&read.state(clock_actor())?)
        .map_err(|_| StablecoinApiError::new("invalid_clock"))?;
    Ok(clock.timestamp)
}
#[cfg(test)]
mod tests {
    use stablecoin_core::math::{FIXED_POINT_ONE, MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS};

    use super::*;
    use crate::{
        account::account_id_hex,
        api::test_support::{clock, engine, engine_read, PROGRAM},
    };
    fn request(
        anchor: u128,
        fee: u128,
        accrued: u64,
        price: u128,
        rate: u128,
        updated: u64,
        now: u64,
    ) -> CurrentGlobalStateRequest {
        let mut e = engine();
        e.fee.accumulated_rate_at_last_accrual = anchor;
        e.fee.last_accrued_at = accrued;
        e.parameters.stability_fee_per_millisecond = fee;
        e.redemption.redemption_price_at_last_update = price;
        e.redemption.redemption_rate_per_millisecond = rate;
        e.redemption.last_updated_at = updated;
        CurrentGlobalStateRequest {
            stablecoin_program_id: account_id_hex(PROGRAM),
            engine: engine_read(e),
            clock: clock(now),
        }
    }
    fn value(request: CurrentGlobalStateRequest) -> serde_json::Value {
        current_global_state(request).expect("projection succeeds")
    }

    #[test]
    fn identity_projection_preserves_maximum_anchors_as_exact_strings() {
        let projected = value(request(
            u128::MAX,
            FIXED_POINT_ONE,
            99,
            u128::MAX,
            FIXED_POINT_ONE,
            99,
            99,
        ));

        assert_eq!(
            projected["accumulatedRateAtLastAccrual"],
            u128::MAX.to_string()
        );
        assert_eq!(
            projected["redemptionPriceAtLastUpdate"],
            u128::MAX.to_string()
        );
        assert_eq!(projected["currentAccumulatedRate"], u128::MAX.to_string());
        assert_eq!(projected["currentRedemptionPrice"], u128::MAX.to_string());
        assert_eq!(projected["lastAccruedAt"], "99");
        assert_eq!(projected["lastUpdatedAt"], "99");
        assert_eq!(projected["projectedAt"], "99");
        assert_eq!(projected["minimumDebtAmount"], "1");
        assert_eq!(projected["debtCeiling"], u128::MAX.to_string());
        assert_eq!(projected["totalNormalizedDebtAmount"], "0");
    }

    #[test]
    fn growth_and_decay_match_the_core_projection_helpers() {
        let growth_rate = FIXED_POINT_ONE + 10_u128.pow(20);
        let decay_rate = FIXED_POINT_ONE - 10_u128.pow(20);
        let anchor = FIXED_POINT_ONE * 2;
        let projected = value(request(
            anchor,
            growth_rate,
            100,
            anchor,
            decay_rate,
            100,
            110,
        ));

        assert_eq!(
            projected["currentAccumulatedRate"],
            compute_current_accumulated_rate(anchor, growth_rate, 100, 110).to_string()
        );
        assert_eq!(
            projected["currentRedemptionPrice"],
            compute_current_redemption_price(anchor, decay_rate, 100, 110).to_string()
        );
    }

    #[test]
    fn inverted_timestamps_collapse_both_projections_to_their_anchors() {
        let accumulator_anchor = FIXED_POINT_ONE * 3;
        let redemption_anchor = FIXED_POINT_ONE * 4;
        let projected = value(request(
            accumulator_anchor,
            FIXED_POINT_ONE + 10_u128.pow(20),
            200,
            redemption_anchor,
            FIXED_POINT_ONE - 10_u128.pow(20),
            300,
            100,
        ));

        assert_eq!(
            projected["currentAccumulatedRate"],
            accumulator_anchor.to_string()
        );
        assert_eq!(
            projected["currentRedemptionPrice"],
            redemption_anchor.to_string()
        );
        assert_eq!(projected["projectedAt"], "100");
    }

    #[test]
    fn beyond_the_window_matches_projection_at_the_exact_seven_day_clamp() {
        let rate = FIXED_POINT_ONE + 1;
        let at_clamp = value(request(
            FIXED_POINT_ONE,
            rate,
            0,
            FIXED_POINT_ONE,
            rate,
            0,
            MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS,
        ));
        let beyond_clamp = value(request(
            FIXED_POINT_ONE,
            rate,
            0,
            FIXED_POINT_ONE,
            rate,
            0,
            u64::MAX,
        ));

        assert_eq!(
            at_clamp["currentAccumulatedRate"],
            beyond_clamp["currentAccumulatedRate"]
        );
        assert_eq!(
            at_clamp["currentRedemptionPrice"],
            beyond_clamp["currentRedemptionPrice"]
        );
        assert_eq!(beyond_clamp["projectedAt"], u64::MAX.to_string());
    }
}
