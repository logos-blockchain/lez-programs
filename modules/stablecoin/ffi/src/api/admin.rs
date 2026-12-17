use lee_core::account::{AccountId, Actor};
use stablecoin_core::{
    debt_limits::valid_debt_limits,
    math::FIXED_POINT_ONE,
    protocol_parameters::{
        MAXIMUM_CONTROLLER_INTEGRAL_GAIN, MAXIMUM_CONTROLLER_PROPORTIONAL_GAIN,
        MAXIMUM_STABILITY_FEE_PER_MILLISECOND,
    },
    Engine, Message,
};

use super::{
    actors::Plan,
    debt::checked_accumulator,
    decode::engine,
    parse_stablecoin_program_id,
    plan::{parse_account_id, parse_account_id_value, parse_i128, parse_u128, parse_u64},
    projection::clock_timestamp,
    quote::check_oracle,
    AdminPlanContext, SetAdminPlanRequest, SetControllerGainsPlanRequest, SetDebtLimitsPlanRequest,
    SetFreezeAuthorityPlanRequest, SetMarketPriceOraclePlanRequest,
    SetMinimumCollateralizationRatioPlanRequest, SetStabilityFeePerMillisecondPlanRequest,
    SetTimingParametersPlanRequest, StablecoinApiError, StablecoinResult,
};

struct ValidatedAdmin {
    program_id: AccountId,
    admin: AccountId,
    engine: Engine,
}

impl ValidatedAdmin {
    fn read(context: &AdminPlanContext) -> Result<Self, StablecoinApiError> {
        let program_id = parse_stablecoin_program_id(&context.stablecoin_program_id)?;
        let admin = parse_account_id(&context.admin_id)?;
        let engine = engine(program_id, &context.engine)?;
        if admin != engine.parameters.admin_account_id {
            return Err(StablecoinApiError::new("admin_mismatch"));
        }
        Ok(Self {
            program_id,
            admin,
            engine,
        })
    }

    fn plan(self, instruction: Message) -> StablecoinResult {
        let mut plan = Plan::new(self.admin, self.program_id, true);
        plan.engine(self.program_id);
        if matches!(instruction, Message::SetStabilityFeePerMillisecond { .. }) {
            plan.accrual(self.program_id, &self.engine.parameters);
        }
        plan.message(instruction)
    }
}

/// Plan one atomic old-rate accrual and replacement by the current admin.
/// Frozen and unchanged-rate requests remain valid and still submit.
pub fn set_stability_fee_per_millisecond_plan(
    request: SetStabilityFeePerMillisecondPlanRequest,
) -> StablecoinResult {
    let context = ValidatedAdmin::read(&request.context)?;
    let new_rate = parse_u128(&request.new_rate)?;
    fee_in_band(new_rate)?;
    let accumulator = &context.engine.fee;
    let now = clock_timestamp(&request.clock)?;
    checked_accumulator(
        accumulator.accumulated_rate_at_last_accrual,
        context.engine.parameters.stability_fee_per_millisecond,
        accumulator.last_accrued_at,
        now,
    )
    .ok_or_else(|| StablecoinApiError::new("stability_fee_arithmetic_error"))?;
    context.plan(Message::SetStabilityFeePerMillisecond { new_rate })
}

/// Plan a ratio update by the currently stored admin, including while frozen.
pub fn set_minimum_collateralization_ratio_plan(
    request: SetMinimumCollateralizationRatioPlanRequest,
) -> StablecoinResult {
    let context = ValidatedAdmin::read(&request.context)?;
    let new_ratio = parse_u128(&request.new_ratio)?;
    ratio_in_band(new_ratio)?;
    context.plan(Message::SetMinimumCollateralizationRatio { new_ratio })
}

/// Plan both gains in one instruction without resetting redemption state.
pub fn set_controller_gains_plan(request: SetControllerGainsPlanRequest) -> StablecoinResult {
    let context = ValidatedAdmin::read(&request.context)?;
    let new_proportional_gain = parse_i128(&request.new_proportional_gain)?;
    let new_integral_gain = parse_i128(&request.new_integral_gain)?;
    gains_in_band(new_proportional_gain, new_integral_gain)?;
    context.plan(Message::SetControllerGains {
        new_proportional_gain,
        new_integral_gain,
    })
}

/// Plan both timing fields in one instruction, with inclusive native limits.
pub fn set_timing_parameters_plan(request: SetTimingParametersPlanRequest) -> StablecoinResult {
    let context = ValidatedAdmin::read(&request.context)?;
    let new_minimum_milliseconds_between_rate_updates =
        parse_u64(&request.new_minimum_milliseconds_between_rate_updates)?;
    let new_maximum_oracle_price_age_milliseconds =
        parse_u64(&request.new_maximum_oracle_price_age_milliseconds)?;
    timing_in_band(
        new_minimum_milliseconds_between_rate_updates,
        new_maximum_oracle_price_age_milliseconds,
    )?;
    context.plan(Message::SetTimingParameters {
        minimum_milliseconds_between_rate_updates: new_minimum_milliseconds_between_rate_updates,
        maximum_oracle_price_age_milliseconds: new_maximum_oracle_price_age_milliseconds,
    })
}

/// Plan immediate one-step admin rotation. The new handle is not a signer.
pub fn set_admin_plan(request: SetAdminPlanRequest) -> StablecoinResult {
    let context = ValidatedAdmin::read(&request.context)?;
    let new_admin_account_id = parse_account_id_value(&request.new_admin_id)?;
    context.plan(Message::SetAdmin {
        new_admin_account_id,
    })
}

/// Plan freeze-authority rotation authorized by the admin, not the old authority.
pub fn set_freeze_authority_plan(request: SetFreezeAuthorityPlanRequest) -> StablecoinResult {
    let context = ValidatedAdmin::read(&request.context)?;
    let new_freeze_authority_account_id = parse_account_id_value(&request.new_freeze_authority_id)?;
    context.plan(Message::SetFreezeAuthority {
        new_freeze_authority_account_id,
    })
}

/// Plan oracle replacement by the admin. Bind the expected producer with the
/// address. Price, observation age, and the frozen flag do not block replacement.
pub fn set_market_price_oracle_plan(request: SetMarketPriceOraclePlanRequest) -> StablecoinResult {
    let context = ValidatedAdmin::read(&request.context)?;
    let new_oracle_id = parse_account_id(&request.new_oracle_id)?;
    let new_oracle_program_id = parse_account_id(&request.new_oracle_program_id)?;
    check_oracle(
        &request.new_oracle,
        Actor::new(new_oracle_id, new_oracle_program_id),
        request.twap_oracle_program_id.as_deref(),
        context.engine.parameters.stablecoin_definition_id,
        context.engine.parameters.collateral_definition_id,
    )?;
    context.plan(Message::SetMarketPriceOracle {
        oracle_account_id: new_oracle_id,
        oracle_program_id: new_oracle_program_id,
    })
}

/// Update both debt limits atomically, including below current accrued debt.
pub fn set_debt_limits_plan(request: SetDebtLimitsPlanRequest) -> StablecoinResult {
    let context = ValidatedAdmin::read(&request.context)?;
    let minimum_debt_amount = parse_u128(&request.minimum_debt_amount)?;
    let debt_ceiling = parse_u128(&request.debt_ceiling)?;
    if !valid_debt_limits(minimum_debt_amount, debt_ceiling) {
        return Err(StablecoinApiError::new("invalid_debt_limits"));
    }
    context.plan(Message::SetDebtLimits {
        minimum_debt_amount,
        debt_ceiling,
    })
}

pub(super) fn fee_in_band(rate: u128) -> Result<(), StablecoinApiError> {
    if !(FIXED_POINT_ONE..=MAXIMUM_STABILITY_FEE_PER_MILLISECOND).contains(&rate) {
        return Err(StablecoinApiError::new("stability_fee_out_of_band"));
    }
    Ok(())
}

pub(super) fn ratio_in_band(ratio: u128) -> Result<(), StablecoinApiError> {
    if !(FIXED_POINT_ONE * 110 / 100..=FIXED_POINT_ONE * 10).contains(&ratio) {
        return Err(StablecoinApiError::new(
            "collateralization_ratio_out_of_band",
        ));
    }
    Ok(())
}

pub(super) fn gains_in_band(proportional: i128, integral: i128) -> Result<(), StablecoinApiError> {
    if !(0..=MAXIMUM_CONTROLLER_PROPORTIONAL_GAIN).contains(&proportional)
        || !(0..=MAXIMUM_CONTROLLER_INTEGRAL_GAIN).contains(&integral)
    {
        return Err(StablecoinApiError::new("controller_gains_out_of_band"));
    }
    Ok(())
}

pub(super) fn timing_in_band(interval: u64, max_age: u64) -> Result<(), StablecoinApiError> {
    if !(1..=86_400_000).contains(&interval) || !(1..=86_400_000).contains(&max_age) {
        return Err(StablecoinApiError::new("timing_parameters_out_of_band"));
    }
    Ok(())
}
