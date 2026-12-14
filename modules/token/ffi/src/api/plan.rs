use lee_core::account::AccountId;
use risc0_binfmt::ProgramBinary;
use serde_json::{json, Value};
use token_core::{Message, MAX_NAME_LEN};

use super::{
    parse_token_program_id,
    request::{
        BurnPlanRequest, CreateFungiblePlanRequest, InitializeHoldingPlanRequest, MintPlanRequest,
        MintWithAuthorityPlanRequest, ProgramIdRequest, SetAuthorityPlanRequest,
        SetAuthorityWithAuthorityPlanRequest, TransferPlanRequest,
    },
    TokenApiError, TokenResult,
};
use crate::account::{account_id_from_hex, account_id_hex};

/// Computes a binary's ImageID.
///
/// This is **not** the program's address: a program is addressed by the `ProgramHeader`
/// account it was deployed to. Use this to check that a binary matches a header's
/// `image_id`, not to work out where the program lives.
///
/// `imageIdBase58` is the same bytes as a base58 account id.
pub fn program_id(request: ProgramIdRequest) -> TokenResult {
    let elf = hex::decode(&request.elf).map_err(|_| TokenApiError::new("bad_request"))?;
    let binary = ProgramBinary::decode(&elf).map_err(|_| TokenApiError::new("bad_request"))?;
    let image_id: lee_core::program::ProgramId = binary
        .compute_image_id()
        .map_err(|_| TokenApiError::new("backend_error"))?
        .into();
    // The words little-endian, as the header stores `image_id`.
    let mut bytes = [0_u8; 32];
    for (chunk, word) in bytes.chunks_exact_mut(4).zip(image_id) {
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    let bijection_id = AccountId::new(bytes);
    Ok(json!({
        "imageId": hex::encode(bijection_id.into_value()),
        "imageIdBase58": bijection_id.to_string(),
    }))
}

/// One account the transaction names, and whether it signs.
struct Mention {
    id: AccountId,
    signs: bool,
}

const fn signer(id: AccountId) -> Mention {
    Mention { id, signs: true }
}

const fn declared(id: AccountId) -> Mention {
    Mention { id, signs: false }
}

/// Root to `(definition, token)`. Signs: definition, holding.
pub fn create_fungible_plan(request: CreateFungiblePlanRequest) -> TokenResult {
    let program_id = parse_token_program_id(&request.token_program_id)?;
    let definition = parse_account_id(&request.definition_target_id)?;
    let holding = parse_account_id(&request.holding_target_id)?;
    if request.name.is_empty() || request.name.len() > MAX_NAME_LEN {
        return Err(TokenApiError::new("invalid_name"));
    }
    let total_supply = parse_amount(&request.total_supply_raw)?;
    let mint_authority = parse_authority_sentinel(&request.mint_authority, definition)?;
    plan_response(
        program_id,
        [signer(definition), signer(holding)],
        &Message::NewDefinition {
            name: request.name,
            total_supply,
            mint_authority,
            holding,
        },
    )
}

/// Root to `(holding, token)`, which asks the definition. Signs: holding.
pub fn initialize_holding_plan(request: InitializeHoldingPlanRequest) -> TokenResult {
    let program_id = parse_token_program_id(&request.token_program_id)?;
    let definition = parse_account_id(&request.definition_id)?;
    let holding = parse_account_id(&request.holding_target_id)?;
    plan_response(
        program_id,
        [signer(holding), declared(definition)],
        &Message::InitializeHolding { definition },
    )
}

/// Root to the sender's holding. Signs: sender. The recipient must already hold the token.
pub fn transfer_plan(request: TransferPlanRequest) -> TokenResult {
    let program_id = parse_token_program_id(&request.token_program_id)?;
    let sender = parse_account_id(&request.sender_holding_id)?;
    let recipient = parse_account_id(&request.recipient_holding_id)?;
    let amount = parse_amount(&request.amount_raw)?;
    plan_response(
        program_id,
        [signer(sender), declared(recipient)],
        &Message::Transfer {
            to: recipient,
            amount,
        },
    )
}

/// Root to the holding, which lowers its definition's supply. Signs: holding.
pub fn burn_plan(request: BurnPlanRequest) -> TokenResult {
    let program_id = parse_token_program_id(&request.token_program_id)?;
    let definition = parse_account_id(&request.definition_id)?;
    let holding = parse_account_id(&request.holding_id)?;
    let amount = parse_amount(&request.amount_raw)?;
    plan_response(
        program_id,
        [signer(holding), declared(definition)],
        &Message::Burn { amount },
    )
}

/// Self authority: root to `(definition, token)`. Signs: definition.
pub fn mint_plan(request: MintPlanRequest) -> TokenResult {
    let program_id = parse_token_program_id(&request.token_program_id)?;
    let definition = parse_account_id(&request.definition_id)?;
    let holding = parse_account_id(&request.holding_id)?;
    let amount = parse_amount(&request.amount_raw)?;
    plan_response(
        program_id,
        [signer(definition), declared(holding)],
        &Message::Mint {
            definition,
            to: holding,
            amount,
        },
    )
}

/// External authority: root to `(authority, token)`, which forwards. Signs: authority.
///
/// An authority may mint into its own holding: the account is then named once, signing.
pub fn mint_with_authority_plan(request: MintWithAuthorityPlanRequest) -> TokenResult {
    let program_id = parse_token_program_id(&request.token_program_id)?;
    let definition = parse_account_id(&request.definition_id)?;
    let holding = parse_account_id(&request.holding_id)?;
    let authority = parse_authority_id(&request.authority_id)?;
    let amount = parse_amount(&request.amount_raw)?;
    let mut mentions = vec![signer(authority), declared(definition)];
    if holding != authority {
        mentions.push(declared(holding));
    }
    plan_response(
        program_id,
        mentions,
        &Message::Mint {
            definition,
            to: holding,
            amount,
        },
    )
}

/// Self authority: root to `(definition, token)`. Signs: definition.
pub fn set_authority_plan(request: SetAuthorityPlanRequest) -> TokenResult {
    let program_id = parse_token_program_id(&request.token_program_id)?;
    let definition = parse_account_id(&request.definition_id)?;
    let new_authority = parse_authority_sentinel(&request.new_authority, definition)?;
    plan_response(
        program_id,
        [signer(definition)],
        &Message::SetAuthority {
            definition,
            new_authority,
        },
    )
}

/// External authority: root to `(authority, token)`, which forwards. Signs: authority.
pub fn set_authority_with_authority_plan(
    request: SetAuthorityWithAuthorityPlanRequest,
) -> TokenResult {
    let program_id = parse_token_program_id(&request.token_program_id)?;
    let definition = parse_account_id(&request.definition_id)?;
    let authority = parse_authority_id(&request.authority_id)?;
    let new_authority = parse_authority_sentinel(&request.new_authority, definition)?;
    plan_response(
        program_id,
        [signer(authority), declared(definition)],
        &Message::SetAuthority {
            definition,
            new_authority,
        },
    )
}

fn parse_account_id(value: &str) -> Result<AccountId, TokenApiError> {
    account_id_from_hex(value).ok_or_else(|| TokenApiError::new("invalid_account_id"))
}

fn parse_authority_id(value: &str) -> Result<AccountId, TokenApiError> {
    let authority =
        account_id_from_hex(value).ok_or_else(|| TokenApiError::new("invalid_authority"))?;
    reject_zero_account_id(authority, "invalid_authority")?;
    Ok(authority)
}

fn parse_amount(value: &Value) -> Result<u128, TokenApiError> {
    match value {
        Value::String(raw) => parse_amount_string(raw),
        Value::Number(raw) => raw
            .as_u64()
            .map(u128::from)
            .ok_or_else(|| TokenApiError::new("bad_amount")),
        _ => Err(TokenApiError::new("bad_amount")),
    }
}

fn parse_amount_string(value: &str) -> Result<u128, TokenApiError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(TokenApiError::new("bad_amount"));
    }
    let normalized = if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
    .trim();
    if normalized.is_empty() || !normalized.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(TokenApiError::new("bad_amount"));
    }
    normalized
        .parse::<u128>()
        .map_err(|_| TokenApiError::new("bad_amount"))
}

/// `none`, `self` (the definition) or an account id.
fn parse_authority_sentinel(
    value: &str,
    self_id: AccountId,
) -> Result<Option<AccountId>, TokenApiError> {
    let trimmed = value.trim();
    if trimmed.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    if trimmed.eq_ignore_ascii_case("self") {
        reject_zero_account_id(self_id, "invalid_authority")?;
        return Ok(Some(self_id));
    }
    let authority =
        account_id_from_hex(trimmed).ok_or_else(|| TokenApiError::new("invalid_authority"))?;
    reject_zero_account_id(authority, "invalid_authority")?;
    Ok(Some(authority))
}

fn reject_zero_account_id(account_id: AccountId, code: &'static str) -> Result<(), TokenApiError> {
    if account_id.value() == &[0_u8; 32] {
        return Err(TokenApiError::new(code));
    }
    Ok(())
}

/// The transaction for `lez_core`'s `send_generic_public_transaction`.
///
/// Every mention is the token program's actor on that account, and the first is the root.
/// `message` is the Borsh-encoded `token_core::Message`, as an array of bytes.
fn plan_response(
    program_id: AccountId,
    mentions: impl Into<Vec<Mention>>,
    message: &Message,
) -> TokenResult {
    let mentions = mentions.into();
    for (index, mention) in mentions.iter().enumerate() {
        if mentions[..index].iter().any(|other| other.id == mention.id) {
            return Err(TokenApiError::new("duplicate_account_id"));
        }
    }
    let message = borsh::to_vec(message).map_err(|_| TokenApiError::new("backend_error"))?;
    let program_id_hex = account_id_hex(program_id);
    Ok(json!({
        "programId": program_id_hex,
        "accountIds": mentions.iter().map(|mention| account_id_hex(mention.id)).collect::<Vec<_>>(),
        "rootMention": 0,
        "signingRequirements": mentions.iter().map(|mention| mention.signs).collect::<Vec<_>>(),
        "actorPrograms": vec![program_id_hex; mentions.len()],
        "message": message,
    }))
}
