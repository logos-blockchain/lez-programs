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
    let mut plan = Plan::new(owner, program_id, true);
    plan.engine(program_id);
    let message = Message::WithdrawCollateral {
        to: destination_id,
        amount,
    };
    if amount == 0 {
        return plan.message(message);
    }

    let token = parameters.token_program_id;
    let vault = Actor::new(compute_position_vault_pda(program_id, owner), token);
    let destination = Actor::new(destination_id, token);
    if destination == vault {
        return Err(StablecoinApiError::new("invalid_user_collateral_holding"));
    }
    let missing_read = || StablecoinApiError::new("bad_request");
    let vault_balance = holding_balance(
        request.vault.as_ref().ok_or_else(missing_read)?,
        vault,
        parameters.collateral_definition_id,
        "invalid_position_vault",
    )?;
    let destination_balance = holding_balance(
        request
            .user_collateral_holding
            .as_ref()
            .ok_or_else(missing_read)?,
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
    if position.normalized_debt_amount != 0 {
        let now = clock_timestamp(request.clock.as_ref().ok_or_else(missing_read)?)?;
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
        plan.add(clock_actor(), false);
    }
    plan.add(vault, false);
    plan.add(destination, false);
    plan.message(message)
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use stablecoin_core::{compute_engine_pda, Position, StablecoinState};

    use super::*;
    use crate::{
        account::account_id_hex,
        api::test_support::{engine, engine_read, id, read, PROGRAM, TOKEN},
    };

    fn request(frozen: bool, debt: u128) -> WithdrawCollateralPlanRequest {
        let owner = id(7);
        let mut engine = engine();
        engine.parameters.is_frozen = frozen;
        let position = Position {
            token_program_id: TOKEN,
            collateral_definition_id: engine.parameters.collateral_definition_id,
            collateral_amount: 10,
            normalized_debt_amount: debt,
            pending_burn: None,
        };
        WithdrawCollateralPlanRequest {
            stablecoin_program_id: account_id_hex(PROGRAM),
            owner_id: account_id_hex(owner),
            position_nonce: (),
            amount: json!("0"),
            user_collateral_holding_id: account_id_hex(id(8)),
            position: read(
                Actor::new(owner, PROGRAM),
                StablecoinState::Position(position).encode(),
            ),
            engine: engine_read(engine),
            vault: None,
            user_collateral_holding: None,
            clock: None,
        }
    }

    #[test]
    fn zero_withdrawal_only_mentions_owner_and_engine() {
        let owner = id(7);
        let vault = compute_position_vault_pda(PROGRAM, owner);
        let mut request = request(false, 1);
        request.user_collateral_holding_id = account_id_hex(vault);
        request.vault = Some(read(Actor::new(vault, TOKEN), vec![0xff]));
        let plan = withdraw_collateral_plan(request).unwrap();
        assert_eq!(
            plan["accountIds"],
            json!([
                account_id_hex(owner),
                account_id_hex(compute_engine_pda(PROGRAM))
            ])
        );
        assert_eq!(plan["signingRequirements"], json!([true, false]));
        assert_eq!(
            plan["message"],
            json!(borsh::to_vec(&Message::WithdrawCollateral {
                to: vault,
                amount: 0
            })
            .unwrap())
        );
    }

    #[test]
    fn zero_withdrawal_still_requires_an_owner_position_and_engine_approval() {
        assert!(withdraw_collateral_plan(request(true, 0)).is_ok());
        assert_eq!(
            withdraw_collateral_plan(request(true, 1))
                .unwrap_err()
                .code(),
            "protocol_frozen"
        );
        let mut missing_position = request(false, 0);
        missing_position.position = read(Actor::new(id(7), PROGRAM), vec![]);
        assert_eq!(
            withdraw_collateral_plan(missing_position)
                .unwrap_err()
                .code(),
            "position_not_found"
        );
    }
}
