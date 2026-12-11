use lee_core::account::{AccountId, Actor};
use serde_json::{json, Value};
use stablecoin_core::{compute_position_vault_pda, Position, StablecoinState};

use super::{
    parse_stablecoin_program_id, plan::parse_account_id, DecodePositionRequest,
    PositionInfoRequest, StablecoinApiError, StablecoinResult,
};
use crate::{account::account_id_hex, AccountRead};

pub fn position_info(request: PositionInfoRequest) -> StablecoinResult {
    let program = parse_stablecoin_program_id(&request.stablecoin_program_id)?;
    Ok(identity(program, parse_account_id(&request.owner_id)?))
}

pub fn decode_position(request: DecodePositionRequest) -> StablecoinResult {
    let program = parse_stablecoin_program_id(&request.stablecoin_program_id)?;
    let owner = parse_account_id(&request.owner_id)?;
    let position = validated_position(program, owner, &request.position)?;
    let mut value = identity(program, owner);
    value["collateralAmount"] = json!(position.collateral_amount.to_string());
    value["normalizedDebtAmount"] = json!(position.normalized_debt_amount.to_string());
    Ok(value)
}

pub(super) fn validated_position(
    program: AccountId,
    owner: AccountId,
    read: &AccountRead,
) -> Result<Position, StablecoinApiError> {
    let bytes = read.state(Actor::new(owner, program))?;
    if bytes.is_empty() {
        return Err(StablecoinApiError::new("position_not_found"));
    }
    match borsh::from_slice(&bytes) {
        Ok(StablecoinState::Position(position)) => Ok(position),
        _ => Err(StablecoinApiError::new("invalid_position_data")),
    }
}

pub(super) fn identity(program: AccountId, owner: AccountId) -> Value {
    let vault = compute_position_vault_pda(program, owner);
    json!({
        "ownerId": owner.to_string(), "ownerIdHex": account_id_hex(owner),
        "positionId": owner.to_string(), "positionIdHex": account_id_hex(owner),
        "vaultId": vault.to_string(), "vaultIdHex": account_id_hex(vault),
    })
}
