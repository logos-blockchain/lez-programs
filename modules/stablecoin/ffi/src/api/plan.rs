use clock_core::clock_actor;
use lee_core::account::{AccountId, Actor};
use serde_json::Value;
use stablecoin_core::{
    compute_engine_pda, compute_position_vault_pda, compute_stablecoin_definition_pda,
    compute_surplus_holding_pda,
    debt_limits::{meets_debt_floor, valid_debt_limits},
    math::{compute_current_accumulated_rate, compute_repayment},
    Engine, Message, MAXIMUM_REDEMPTION_PRICE, MAX_NAME_LEN, MINIMUM_REDEMPTION_PRICE,
};

use super::{
    actors::{definition, holding_balance, Plan},
    admin::{fee_in_band, gains_in_band, ratio_in_band, timing_in_band},
    decode::engine,
    parse_stablecoin_program_id,
    position::{identity, validated_position},
    projection::clock_timestamp,
    quote::{check_oracle, redemption_rate_update_quote, MarketPriceOracle},
    AccrueStabilityFeePlanRequest, DepositCollateralPlanRequest, InitializeProgramPlanRequest,
    OpenPositionPlanRequest, PositionAddressesRequest, RedemptionRateUpdateQuoteRequest,
    RefreshGlobalsPlanRequest, RepayDebtPlanRequest, StablecoinApiError, StablecoinResult,
    UpdateRedemptionRatePlanRequest,
};
use crate::account::account_id_from_hex;

pub fn initialize_program_plan(request: InitializeProgramPlanRequest) -> StablecoinResult {
    let program_id = parse_stablecoin_program_id(&request.stablecoin_program_id)?;
    let admin = parse_account_id(&request.admin_id)?;
    let freeze_authority = parse_account_id(&request.freeze_authority_id)?;
    let market_price_oracle_program_id = parse_account_id(&request.market_price_oracle_program_id)?;
    let token_program_id = parse_account_id(&request.token_program_id)?;
    let collateral_definition_id = parse_account_id(&request.collateral_definition_id)?;
    let market_price_oracle_id = parse_account_id(&request.market_price_oracle_id)?;
    let definition_id = compute_stablecoin_definition_pda(program_id);
    definition(
        &request.collateral_definition,
        Actor::new(collateral_definition_id, token_program_id),
        "invalid_collateral_definition",
    )?;
    check_oracle(
        &request.market_price_oracle,
        Actor::new(market_price_oracle_id, market_price_oracle_program_id),
        request.twap_oracle_program_id.as_deref(),
        definition_id,
        collateral_definition_id,
    )?;
    if !request
        .engine
        .state(Actor::new(compute_engine_pda(program_id), program_id))?
        .is_empty()
    {
        return Err(StablecoinApiError::new("already_initialized"));
    }
    let initial_stability_fee_per_millisecond =
        parse_u128(&request.initial_stability_fee_per_millisecond)?;
    let initial_controller_proportional_gain =
        parse_i128(&request.initial_controller_proportional_gain)?;
    let initial_controller_integral_gain = parse_i128(&request.initial_controller_integral_gain)?;
    let initial_minimum_collateralization_ratio =
        parse_u128(&request.initial_minimum_collateralization_ratio)?;
    let minimum_milliseconds_between_rate_updates =
        parse_u64(&request.minimum_milliseconds_between_rate_updates)?;
    let maximum_oracle_price_age_milliseconds =
        parse_u64(&request.maximum_oracle_price_age_milliseconds)?;
    let initial_redemption_price = parse_u128(&request.initial_redemption_price)?;
    fee_in_band(initial_stability_fee_per_millisecond)?;
    ratio_in_band(initial_minimum_collateralization_ratio)?;
    gains_in_band(
        initial_controller_proportional_gain,
        initial_controller_integral_gain,
    )?;
    timing_in_band(
        minimum_milliseconds_between_rate_updates,
        maximum_oracle_price_age_milliseconds,
    )?;
    if !(MINIMUM_REDEMPTION_PRICE..=MAXIMUM_REDEMPTION_PRICE).contains(&initial_redemption_price) {
        return Err(StablecoinApiError::new("redemption_price_out_of_band"));
    }
    if !(1..=MAX_NAME_LEN).contains(&request.stablecoin_name.len()) {
        return Err(StablecoinApiError::new("invalid_stablecoin_name"));
    }

    let minimum_debt_amount = parse_u128(&request.minimum_debt_amount)?;
    let debt_ceiling = parse_u128(&request.debt_ceiling)?;
    if !valid_debt_limits(minimum_debt_amount, debt_ceiling) {
        return Err(StablecoinApiError::new("invalid_debt_limits"));
    }
    let instruction = Message::Initialize {
        token_program_id,
        collateral_definition_id,
        market_price_oracle_id,
        freeze_authority_account_id: freeze_authority,
        initial_stability_fee_per_millisecond,
        initial_controller_proportional_gain,
        initial_controller_integral_gain,
        initial_minimum_collateralization_ratio,
        minimum_milliseconds_between_rate_updates,
        maximum_oracle_price_age_milliseconds,
        initial_redemption_price,
        stablecoin_name: request.stablecoin_name,
        initial_admin_account_id: admin,
        minimum_debt_amount,
        debt_ceiling,
        market_price_oracle_program_id,
    };

    let mut plan = Plan::new(program_id, program_id, true);
    plan.add(Actor::new(program_id, token_program_id), true);
    plan.add(Actor::new(definition_id, token_program_id), false);
    plan.add(
        Actor::new(compute_surplus_holding_pda(program_id), token_program_id),
        false,
    );
    plan.engine(program_id);
    plan.add(clock_actor(), false);
    plan.message(instruction)
}

pub fn open_position_plan(request: OpenPositionPlanRequest) -> StablecoinResult {
    let program = parse_stablecoin_program_id(&request.stablecoin_program_id)?;
    let owner = parse_account_id(&request.owner_id)?;
    let holding = parse_account_id(&request.user_collateral_holding_id)?;
    let amount = parse_decimal_u128(&request.initial_collateral_amount)?;
    let params = engine(program, &request.engine)?.parameters;
    if params.is_frozen {
        return Err(StablecoinApiError::new("protocol_frozen"));
    }
    if !request
        .position
        .state(Actor::new(owner, program))?
        .is_empty()
    {
        return Err(StablecoinApiError::new("already_initialized"));
    }
    let token = params.token_program_id;
    let mut plan = Plan::new(owner, program, true);
    plan.engine(program);
    plan.add(
        Actor::new(compute_position_vault_pda(program, owner), token),
        false,
    );
    plan.add(Actor::new(params.collateral_definition_id, token), false);
    if amount != 0 {
        let source = Actor::new(holding, token);
        let balance = holding_balance(
            &request.user_collateral_holding,
            source,
            params.collateral_definition_id,
            "invalid_user_collateral_holding",
        )?;
        if amount > balance {
            return Err(StablecoinApiError::new("insufficient_collateral_balance"));
        }
        plan.add(source, true);
    }
    plan.message(Message::OpenPosition {
        collateral_holding: holding,
        initial_collateral_amount: amount,
    })
}

pub fn position_addresses(request: PositionAddressesRequest) -> StablecoinResult {
    Ok(identity(
        parse_stablecoin_program_id(&request.stablecoin_program_id)?,
        parse_account_id(&request.owner_id)?,
    ))
}

pub fn deposit_collateral_plan(request: DepositCollateralPlanRequest) -> StablecoinResult {
    let program = parse_stablecoin_program_id(&request.stablecoin_program_id)?;
    let owner = parse_account_id(&request.owner_id)?;
    let holding = parse_account_id(&request.user_collateral_holding_id)?;
    let amount = parse_u128(&request.amount)?;
    let position = validated_position(program, owner, &request.position)?;
    let mut plan = Plan::new(owner, program, true);
    if amount != 0 {
        let source = Actor::new(holding, position.token_program_id);
        let balance = holding_balance(
            &request.user_collateral_holding,
            source,
            position.collateral_definition_id,
            "invalid_user_collateral_holding",
        )?;
        if amount > balance {
            return Err(StablecoinApiError::new("insufficient_collateral_balance"));
        }
        position
            .collateral_amount
            .checked_add(amount)
            .ok_or_else(|| StablecoinApiError::new("collateral_amount_overflow"))?;
        plan.add(source, true);
        plan.add(
            Actor::new(
                compute_position_vault_pda(program, owner),
                position.token_program_id,
            ),
            false,
        );
    }
    plan.message(Message::DepositCollateral {
        collateral_holding: holding,
        amount,
    })
}

pub fn repay_debt_plan(request: RepayDebtPlanRequest) -> StablecoinResult {
    let program = parse_stablecoin_program_id(&request.stablecoin_program_id)?;
    let owner = parse_account_id(&request.owner_id)?;
    let holding = parse_account_id(&request.user_stablecoin_holding_id)?;
    let amount = parse_u128(&request.amount)?;
    let position = validated_position(program, owner, &request.position)?;
    let Engine {
        parameters,
        fee: accumulator,
        ..
    } = engine(program, &request.engine)?;
    let token = parameters.token_program_id;
    let source = Actor::new(holding, token);
    let balance = holding_balance(
        &request.user_stablecoin_holding,
        source,
        parameters.stablecoin_definition_id,
        "invalid_user_stablecoin_holding",
    )?;
    let now = clock_timestamp(&request.clock)?;
    // Use the exact narrow arithmetic executed by repay_debt, including its time
    // clamp. Convert its unrepresentable projections into a fallible API result.
    let (current_accumulator, repayment) = std::panic::catch_unwind(|| {
        let current_accumulator = compute_current_accumulated_rate(
            accumulator.accumulated_rate_at_last_accrual,
            parameters.stability_fee_per_millisecond,
            accumulator.last_accrued_at,
            now,
        );
        (
            current_accumulator,
            compute_repayment(amount, position.normalized_debt_amount, current_accumulator),
        )
    })
    .map_err(|_| StablecoinApiError::new("repayment_arithmetic_error"))?;
    if repayment.amount_to_burn > balance {
        return Err(StablecoinApiError::new("insufficient_stablecoin_balance"));
    }
    accumulator
        .total_normalized_debt
        .checked_sub(repayment.normalized_debt_decrement)
        .ok_or_else(|| StablecoinApiError::new("total_debt_arithmetic_error"))?;
    if repayment.normalized_debt_decrement != 0
        && !meets_debt_floor(
            position.normalized_debt_amount - repayment.normalized_debt_decrement,
            current_accumulator,
            parameters.minimum_debt_amount,
        )
    {
        return Err(StablecoinApiError::new("debt_below_minimum"));
    }

    let mut plan = Plan::new(owner, program, true);
    plan.engine(program);
    plan.accrual(program, &parameters);
    plan.add(source, true);
    plan.message(Message::RepayDebt {
        stablecoin_holding: holding,
        maximum_amount: amount,
    })
}

pub fn accrue_stability_fee_plan(request: AccrueStabilityFeePlanRequest) -> StablecoinResult {
    let program = parse_stablecoin_program_id(&request.stablecoin_program_id)?;
    let params = engine(program, &request.engine)?.parameters;
    let mut plan = Plan::new(compute_engine_pda(program), program, false);
    plan.accrual(program, &params);
    plan.message(Message::AccrueStabilityFee)
}

pub fn update_redemption_rate_plan(request: UpdateRedemptionRatePlanRequest) -> StablecoinResult {
    let program = parse_stablecoin_program_id(&request.stablecoin_program_id)?;
    let params = engine(program, &request.engine)?.parameters;
    let quote = redemption_rate_update_quote(RedemptionRateUpdateQuoteRequest {
        stablecoin_program_id: request.stablecoin_program_id,
        twap_oracle_program_id: request.twap_oracle_program_id,
        engine: request.engine,
        market_price_oracle: request.market_price_oracle,
        clock: request.clock,
    })?;
    require_ready_quote(&quote)?;
    let mut plan = Plan::new(compute_engine_pda(program), program, false);
    plan.add(clock_actor(), false);
    plan.add(
        Actor::new(
            params.market_price_oracle_id,
            params.market_price_oracle_program_id,
        ),
        false,
    );
    plan.message(Message::UpdateRedemptionRate)
}

pub fn refresh_globals_plan(request: RefreshGlobalsPlanRequest) -> StablecoinResult {
    let program = parse_stablecoin_program_id(&request.stablecoin_program_id)?;
    let params = engine(program, &request.engine)?.parameters;
    let consult_oracle = MarketPriceOracle::bound(
        &request.market_price_oracle,
        &params,
        request.twap_oracle_program_id.as_deref(),
    )?
    .can_consult();
    let mut plan = Plan::new(compute_engine_pda(program), program, false);
    plan.accrual(program, &params);
    if consult_oracle {
        plan.add(
            Actor::new(
                params.market_price_oracle_id,
                params.market_price_oracle_program_id,
            ),
            false,
        );
    }
    plan.message(Message::RefreshGlobals { consult_oracle })
}
fn require_ready_quote(quote: &Value) -> Result<(), StablecoinApiError> {
    if quote.get("canSubmit").and_then(Value::as_bool) == Some(true) {
        return Ok(());
    }

    let blocker = quote
        .get("errors")
        .and_then(Value::as_array)
        .and_then(|errors| errors.first())
        .and_then(|error| error.get("code"))
        .and_then(Value::as_str);
    let code = match blocker {
        Some("oracle_unavailable") => "oracle_unavailable",
        Some("oracle_future") => "oracle_future",
        Some("oracle_stale") => "oracle_stale",
        Some("oracle_price_zero") => "oracle_price_zero",
        Some("rate_update_too_soon") => "rate_update_too_soon",
        _ => "backend_error",
    };
    Err(StablecoinApiError::new(code))
}

pub(super) fn parse_account_id(value: &str) -> Result<AccountId, StablecoinApiError> {
    let account_id = parse_account_id_value(value)?;
    if account_id.value() == &[0_u8; 32] {
        return Err(StablecoinApiError::new("invalid_account_id"));
    }
    Ok(account_id)
}

// Role setters accept any AccountId value, including zero, just like the native
// instruction. Account inputs still use parse_account_id's nonzero requirement.
pub(super) fn parse_account_id_value(value: &str) -> Result<AccountId, StablecoinApiError> {
    let value = value.trim();
    account_id_from_hex(&value.to_ascii_lowercase(), "account id")
        .or_else(|_| {
            value
                .parse::<AccountId>()
                .map_err(|error| error.to_string())
        })
        .map_err(|_| StablecoinApiError::new("invalid_account_id"))
}

fn decimal_text(value: &str) -> Result<&str, StablecoinApiError> {
    let trimmed = value.trim();
    let unquoted = if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        trimmed[1..trimmed.len() - 1].trim()
    } else {
        trimmed
    };
    if unquoted.is_empty() {
        return Err(StablecoinApiError::new("invalid_numeric_value"));
    }
    Ok(unquoted)
}

pub(super) fn parse_u128(value: &Value) -> Result<u128, StablecoinApiError> {
    match value {
        Value::Number(number) => number
            .as_u64()
            .map(u128::from)
            .ok_or_else(|| StablecoinApiError::new("invalid_numeric_value")),
        Value::String(raw) => {
            let raw = decimal_text(raw)?;
            if !raw.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(StablecoinApiError::new("invalid_numeric_value"));
            }
            raw.parse::<u128>()
                .map_err(|_| StablecoinApiError::new("invalid_numeric_value"))
        }
        _ => Err(StablecoinApiError::new("invalid_numeric_value")),
    }
}

fn parse_decimal_u128(value: &str) -> Result<u128, StablecoinApiError> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(StablecoinApiError::new("invalid_numeric_value"));
    }
    value
        .parse::<u128>()
        .map_err(|_| StablecoinApiError::new("invalid_numeric_value"))
}

pub(super) fn parse_u64(value: &Value) -> Result<u64, StablecoinApiError> {
    match value {
        Value::Number(number) => number
            .as_u64()
            .ok_or_else(|| StablecoinApiError::new("invalid_numeric_value")),
        Value::String(raw) => {
            let raw = decimal_text(raw)?;
            if !raw.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(StablecoinApiError::new("invalid_numeric_value"));
            }
            raw.parse::<u64>()
                .map_err(|_| StablecoinApiError::new("invalid_numeric_value"))
        }
        _ => Err(StablecoinApiError::new("invalid_numeric_value")),
    }
}

pub(super) fn parse_i128(value: &Value) -> Result<i128, StablecoinApiError> {
    match value {
        Value::Number(number) => number
            .as_i64()
            .map(i128::from)
            .or_else(|| number.as_u64().map(i128::from))
            .ok_or_else(|| StablecoinApiError::new("invalid_numeric_value")),
        Value::String(raw) => {
            let raw = decimal_text(raw)?;
            let digits = raw.strip_prefix('-').unwrap_or(raw);
            if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(StablecoinApiError::new("invalid_numeric_value"));
            }
            raw.parse::<i128>()
                .map_err(|_| StablecoinApiError::new("invalid_numeric_value"))
        }
        _ => Err(StablecoinApiError::new("invalid_numeric_value")),
    }
}
