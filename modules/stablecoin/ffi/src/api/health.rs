use alloy_primitives::U512;
use serde_json::json;
use stablecoin_core::{
    collateralization::collateralization_values,
    math::{try_project_rate_wide, FIXED_POINT_ONE},
};

use super::{
    decode::engine, parse_stablecoin_program_id, plan::parse_account_id,
    position::validated_position, projection::clock_timestamp, PositionHealthRequest,
    StablecoinApiError, StablecoinResult,
};
use crate::account::account_id_hex;

/// Quote stored position health using the program's fractional-debt comparison.
pub fn position_health(request: PositionHealthRequest) -> StablecoinResult {
    let program_id = parse_stablecoin_program_id(&request.stablecoin_program_id)?;
    let owner = parse_account_id(&request.owner_id)?;
    let position = validated_position(program_id, owner, &request.position)?;
    let stablecoin_core::Engine {
        parameters,
        fee: accumulator,
        redemption,
        ..
    } = engine(program_id, &request.engine)?;
    let vault_id = stablecoin_core::compute_position_vault_pda(program_id, owner);
    let now = clock_timestamp(&request.clock)?;
    let current_accumulator = try_project_rate_wide(
        accumulator.accumulated_rate_at_last_accrual,
        parameters.stability_fee_per_millisecond,
        accumulator.last_accrued_at,
        now,
    )
    .ok_or_else(|| StablecoinApiError::new("health_projection_overflow"))?;
    let current_redemption_price = try_project_rate_wide(
        redemption.redemption_price_at_last_update,
        redemption.redemption_rate_per_millisecond,
        redemption.last_updated_at,
        now,
    )
    .ok_or_else(|| StablecoinApiError::new("health_projection_overflow"))?;
    let nominal_debt = U512::from(position.normalized_debt_amount)
        .checked_mul(current_accumulator)
        .ok_or_else(|| StablecoinApiError::new("health_arithmetic_overflow"))?
        / U512::from(FIXED_POINT_ONE);
    let values = collateralization_values(
        position.collateral_amount,
        position.normalized_debt_amount,
        current_accumulator,
        current_redemption_price,
        parameters.minimum_collateralization_ratio,
    );
    Ok(json!({
        "ownerId": owner.to_string(), "ownerIdHex": account_id_hex(owner),
        "positionId": owner.to_string(), "positionIdHex": account_id_hex(owner),
        "vaultId": vault_id.to_string(), "vaultIdHex": account_id_hex(vault_id),
        "collateralAmount": position.collateral_amount.to_string(),
        "normalizedDebtAmount": position.normalized_debt_amount.to_string(),
        "currentAccumulatedRate": current_accumulator.to_string(),
        "currentRedemptionPrice": current_redemption_price.to_string(),
        "minimumCollateralizationRatio": parameters.minimum_collateralization_ratio.to_string(),
        "projectedAt": now.to_string(),
        "nominalDebt": nominal_debt.to_string(),
        "collateralValue": values.collateral_value.to_string(),
        "requiredCollateralValue": values.required_collateral_value.to_string(),
        "requirementSaturated": values.requirement_saturated,
        "isCollateralized": values.is_collateralized(),
    }))
}
