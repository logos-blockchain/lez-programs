use lee_core::account::AccountId;
use serde_json::{json, Value};
use token_core::{TokenDefinition, TokenHolding, TokenState};

use super::{
    parse_token_program_id,
    request::{DecodeAccountRequest, DecodeDefinitionRequest, DecodeHoldingRequest},
    TokenApiError, TokenResult,
};
use crate::account::{account_id_hex, program_state, AccountRead, ReadError};

pub fn decode_definition(request: DecodeDefinitionRequest) -> TokenResult {
    match read_token_state(&request.token_program_id, &request.definition)? {
        (id, Some(TokenState::Definition(definition))) => Ok(definition_json(id, &definition)),
        (_, None) => Err(TokenApiError::new("token_program_mismatch")),
        (_, Some(_)) => Err(TokenApiError::new("invalid_definition_data")),
    }
}

pub fn decode_holding(request: DecodeHoldingRequest) -> TokenResult {
    match read_token_state(&request.token_program_id, &request.holding)? {
        (id, Some(TokenState::Holding(holding))) => Ok(holding_json(id, &holding)),
        (_, None) => Err(TokenApiError::new("token_program_mismatch")),
        (_, Some(_)) => Err(TokenApiError::new("invalid_holding_data")),
    }
}

/// Decodes a definition or a holding, whichever the account holds.
pub fn decode_account(request: DecodeAccountRequest) -> TokenResult {
    match read_token_state(&request.token_program_id, &request.account)? {
        (id, Some(TokenState::Definition(definition))) => Ok(definition_json(id, &definition)),
        (id, Some(TokenState::Holding(holding))) => Ok(holding_json(id, &holding)),
        (_, None) => Err(TokenApiError::new("token_program_mismatch")),
    }
}

/// What the token program holds on an account: `empty`, `definition` or `holding`.
///
/// `empty` is what a new definition, a new holding or an initialization needs. A holding
/// also reports its `definitionIdHex`, for checking a transfer or mint recipient.
pub fn account_status(request: DecodeAccountRequest) -> TokenResult {
    let (id, state) = read_token_state(&request.token_program_id, &request.account)?;
    let id_hex = account_id_hex(id);
    Ok(match state {
        None => json!({ "accountIdHex": id_hex, "state": "empty" }),
        Some(TokenState::Definition(_)) => json!({ "accountIdHex": id_hex, "state": "definition" }),
        Some(TokenState::Holding(holding)) => json!({
            "accountIdHex": id_hex,
            "state": "holding",
            "definitionIdHex": account_id_hex(holding.definition_id),
        }),
    })
}

/// The account's id and its decoded token state, `None` when it has none.
fn read_token_state(
    token_program_id: &str,
    read: &AccountRead,
) -> Result<(AccountId, Option<TokenState>), TokenApiError> {
    let program = parse_token_program_id(token_program_id)?;
    let (id, bytes) = program_state(read, program).map_err(|error| match error {
        ReadError::Failed => TokenApiError::new("account_read_failed"),
        ReadError::Malformed => TokenApiError::new("bad_request"),
    })?;
    let state = bytes
        .map(|bytes| {
            // Not `TokenState::decode`: that panics on bytes it can't decode.
            borsh::from_slice::<TokenState>(&bytes)
                .map_err(|_| TokenApiError::new("invalid_account_data"))
        })
        .transpose()?;
    Ok((id, state))
}

fn definition_json(account_id: AccountId, definition: &TokenDefinition) -> Value {
    let authority = definition.authority;
    json!({
        "accountType": "definition",
        "kind": "fungible",
        "accountId": account_id.to_string(),
        "accountIdHex": account_id_hex(account_id),
        "name": definition.name,
        "totalSupplyRaw": definition.total_supply.to_string(),
        "mintAuthorityId": authority.map(|value| value.to_string()),
        "mintAuthorityIdHex": authority.map(account_id_hex),
    })
}

fn holding_json(account_id: AccountId, holding: &TokenHolding) -> Value {
    json!({
        "accountType": "holding",
        "kind": "fungible",
        "accountId": account_id.to_string(),
        "accountIdHex": account_id_hex(account_id),
        "definitionId": holding.definition_id.to_string(),
        "definitionIdHex": account_id_hex(holding.definition_id),
        "balanceRaw": holding.balance.to_string(),
    })
}
