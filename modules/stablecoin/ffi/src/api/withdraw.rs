use clock_core::clock_actor;
use lee_core::account::Actor;
use stablecoin_core::{
    collateralization::collateralization_values,
    compute_position_vault_pda,
    math::{compute_current_accumulated_rate_wide, compute_current_redemption_price_wide},
    Engine, Message,
};

use super::{
    actors::{holding_balance, Plan},
    decode::engine,
    parse_stablecoin_program_id,
    plan::{parse_account_id, parse_u128},
    position::validated_position,
    projection::clock_timestamp,
    StablecoinApiError, StablecoinResult, WithdrawCollateralPlanRequest,
};
/// Validate and plan withdrawal using the native program's post-withdrawal health gate.
pub fn withdraw_collateral_plan(request: WithdrawCollateralPlanRequest) -> StablecoinResult {
    let program_id = parse_stablecoin_program_id(&request.stablecoin_program_id)?;
    let owner = parse_account_id(&request.owner_id)?;
    let amount = parse_u128(&request.amount)?;
    let destination_id = parse_account_id(&request.user_collateral_holding_id)?;
    let Engine {
        parameters,
        fee: accumulator,
        redemption,
        ..
    } = engine(program_id, &request.engine)?;
    let position = validated_position(program_id, owner, &request.position)?;
    if parameters.is_frozen && position.normalized_debt_amount != 0 {
        return Err(StablecoinApiError::new("protocol_frozen"));
    }
    let token = parameters.token_program_id;
    let vault = Actor::new(compute_position_vault_pda(program_id, owner), token);
    let destination = Actor::new(destination_id, token);
    if amount != 0 && destination == vault {
        return Err(StablecoinApiError::new("invalid_user_collateral_holding"));
    }
    let vault_balance = holding_balance(
        &request.vault,
        vault,
        parameters.collateral_definition_id,
        "invalid_position_vault",
    )?;
    let destination_balance = holding_balance(
        &request.user_collateral_holding,
        destination,
        parameters.collateral_definition_id,
        "invalid_user_collateral_holding",
    )?;
    let remaining = position
        .collateral_amount
        .checked_sub(amount)
        .ok_or_else(|| StablecoinApiError::new("withdraw_amount_exceeds_collateral"))?;
    if vault_balance < amount {
        return Err(StablecoinApiError::new("insufficient_vault_balance"));
    }
    destination_balance
        .checked_add(amount)
        .ok_or_else(|| StablecoinApiError::new("collateral_amount_overflow"))?;
    if amount != 0 && position.normalized_debt_amount != 0 {
        let now = clock_timestamp(&request.clock)?;
        let price = compute_current_redemption_price_wide(
            redemption.redemption_price_at_last_update,
            redemption.redemption_rate_per_millisecond,
            redemption.last_updated_at,
            now,
        );
        if price.is_zero() {
            return Err(StablecoinApiError::new("redemption_price_zero"));
        }
        let accumulator = compute_current_accumulated_rate_wide(
            accumulator.accumulated_rate_at_last_accrual,
            parameters.stability_fee_per_millisecond,
            accumulator.last_accrued_at,
            now,
        );
        if !collateralization_values(
            remaining,
            position.normalized_debt_amount,
            accumulator,
            price,
            parameters.minimum_collateralization_ratio,
        )
        .is_collateralized()
        {
            return Err(StablecoinApiError::new("position_undercollateralized"));
        }
    }
    let mut plan = Plan::new(owner, program_id, true);
    plan.engine(program_id);
    if amount != 0 && position.normalized_debt_amount != 0 {
        plan.add(clock_actor(), false);
    }
    plan.add(vault, false);
    plan.add(destination, false);
    plan.message(Message::WithdrawCollateral {
        to: destination_id,
        amount,
    })
}
