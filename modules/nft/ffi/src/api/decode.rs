use lee_core::account::AccountId;
use nft_core::{MetadataStandard, NftCopy, NftDefinition, NftMaster, NftState};
use serde_json::{json, Value};

use super::{
    parse_nft_program_id,
    request::{DecodeAccountRequest, DecodeDefinitionRequest, DecodeHoldingRequest},
    NftApiError, NftResult,
};
use crate::account::{account_id_hex, program_state, AccountRead, ReadError};

pub fn decode_definition(request: DecodeDefinitionRequest) -> NftResult {
    match read_nft_state(&request.nft_program_id, &request.definition)? {
        (id, Some(NftState::Definition(definition))) => Ok(definition_json(id, &definition)),
        (_, None) => Err(NftApiError::new("nft_program_mismatch")),
        (_, Some(_)) => Err(NftApiError::new("invalid_definition_data")),
    }
}

/// Decodes a master or a copy.
pub fn decode_holding(request: DecodeHoldingRequest) -> NftResult {
    match read_nft_state(&request.nft_program_id, &request.holding)? {
        (id, Some(NftState::Master(master))) => Ok(master_json(id, &master)),
        (id, Some(NftState::Copy(copy))) => Ok(copy_json(id, &copy)),
        (_, None) => Err(NftApiError::new("nft_program_mismatch")),
        (_, Some(NftState::Definition(_))) => Err(NftApiError::new("invalid_holding_data")),
    }
}

/// Decodes a definition, a master or a copy, whichever the account holds.
pub fn decode_account(request: DecodeAccountRequest) -> NftResult {
    match read_nft_state(&request.nft_program_id, &request.account)? {
        (id, Some(NftState::Definition(definition))) => Ok(definition_json(id, &definition)),
        (id, Some(NftState::Master(master))) => Ok(master_json(id, &master)),
        (id, Some(NftState::Copy(copy))) => Ok(copy_json(id, &copy)),
        (_, None) => Err(NftApiError::new("nft_program_mismatch")),
    }
}

/// What the NFT program holds on an account: `empty`, `definition`, `master` or `copy`.
///
/// `empty` is what a new definition, master or holding needs. A holding also reports its
/// `definitionIdHex` and whether it `holdsNothing` (what a print or transfer recipient
/// needs); a master its `printBalanceRaw` (it prints while above 1).
pub fn account_status(request: DecodeAccountRequest) -> NftResult {
    let (id, state) = read_nft_state(&request.nft_program_id, &request.account)?;
    let id_hex = account_id_hex(id);
    Ok(match state {
        None => json!({ "accountIdHex": id_hex, "state": "empty" }),
        Some(NftState::Definition(_)) => json!({ "accountIdHex": id_hex, "state": "definition" }),
        Some(NftState::Master(master)) => json!({
            "accountIdHex": id_hex,
            "state": "master",
            "definitionIdHex": account_id_hex(master.definition_id),
            "holdsNothing": master.print_balance == 0,
            "printBalanceRaw": master.print_balance.to_string(),
        }),
        Some(NftState::Copy(copy)) => json!({
            "accountIdHex": id_hex,
            "state": "copy",
            "definitionIdHex": account_id_hex(copy.definition_id),
            "holdsNothing": !copy.owned,
        }),
    })
}

/// The account's id and its decoded NFT state, `None` when it has none.
fn read_nft_state(
    nft_program_id: &str,
    read: &AccountRead,
) -> Result<(AccountId, Option<NftState>), NftApiError> {
    let program = parse_nft_program_id(nft_program_id)?;
    let (id, bytes) = program_state(read, program).map_err(|error| match error {
        ReadError::Failed => NftApiError::new("account_read_failed"),
        ReadError::Malformed => NftApiError::new("bad_request"),
    })?;
    let state = bytes
        .map(|bytes| {
            // Not `NftState::decode`: that panics on bytes it can't decode.
            borsh::from_slice::<NftState>(&bytes)
                .map_err(|_| NftApiError::new("invalid_account_data"))
        })
        .transpose()?;
    Ok((id, state))
}

const fn standard_name(standard: MetadataStandard) -> &'static str {
    match standard {
        MetadataStandard::Simple => "Simple",
        MetadataStandard::Expanded => "Expanded",
    }
}

fn definition_json(account_id: AccountId, definition: &NftDefinition) -> Value {
    json!({
        "accountType": "definition",
        "kind": "nft",
        "accountId": account_id.to_string(),
        "accountIdHex": account_id_hex(account_id),
        "name": definition.name,
        "printableSupplyRaw": definition.printable_supply.to_string(),
        "metadata": {
            "standard": standard_name(definition.metadata.standard),
            "uri": definition.metadata.uri,
            "creators": definition.metadata.creators,
        },
    })
}

fn master_json(account_id: AccountId, master: &NftMaster) -> Value {
    json!({
        "accountType": "holding",
        "kind": "master",
        "accountId": account_id.to_string(),
        "accountIdHex": account_id_hex(account_id),
        "definitionId": master.definition_id.to_string(),
        "definitionIdHex": account_id_hex(master.definition_id),
        "printBalanceRaw": master.print_balance.to_string(),
        "holdsNothing": master.print_balance == 0,
    })
}

fn copy_json(account_id: AccountId, copy: &NftCopy) -> Value {
    json!({
        "accountType": "holding",
        "kind": "copy",
        "accountId": account_id.to_string(),
        "accountIdHex": account_id_hex(account_id),
        "definitionId": copy.definition_id.to_string(),
        "definitionIdHex": account_id_hex(copy.definition_id),
        "owned": copy.owned,
        "holdsNothing": !copy.owned,
    })
}
