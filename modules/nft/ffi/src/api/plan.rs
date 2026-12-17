use lee_core::account::AccountId;
use nft_core::{
    Message, MetadataStandard, NftMetadata, MAX_CREATORS_LEN, MAX_NAME_LEN, MAX_URI_LEN,
};
use risc0_binfmt::ProgramBinary;
use serde_json::{json, Value};

use super::{
    parse_nft_program_id,
    request::{
        BurnPlanRequest, CreateNftPlanRequest, InitializeHoldingPlanRequest, PrintPlanRequest,
        ProgramIdRequest, TransferPlanRequest,
    },
    NftApiError, NftResult,
};
use crate::account::{account_id_from_hex, account_id_hex};

/// Computes a binary's ImageID.
///
/// This is **not** the program's address: a program is addressed by the `ProgramHeader`
/// account it was deployed to. Use this to check that a binary matches a header's
/// `image_id`, not to work out where the program lives.
///
/// `imageIdBase58` is the same bytes as a base58 account id.
pub fn program_id(request: ProgramIdRequest) -> NftResult {
    let elf = hex::decode(&request.elf).map_err(|_| NftApiError::new("bad_request"))?;
    let binary = ProgramBinary::decode(&elf).map_err(|_| NftApiError::new("bad_request"))?;
    let image_id: lee_core::program::ProgramId = binary
        .compute_image_id()
        .map_err(|_| NftApiError::new("backend_error"))?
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

/// Root to `(definition, nft)`, which creates the master with the whole supply.
/// Signs: definition, master.
pub fn create_nft_plan(request: CreateNftPlanRequest) -> NftResult {
    let program_id = parse_nft_program_id(&request.nft_program_id)?;
    let definition = parse_account_id(&request.definition_target_id)?;
    let master = parse_account_id(&request.master_target_id)?;
    if request.name.is_empty() || request.name.len() > MAX_NAME_LEN {
        return Err(NftApiError::new("invalid_name"));
    }
    if request.uri.len() > MAX_URI_LEN {
        return Err(NftApiError::new("invalid_uri"));
    }
    if request.creators.len() > MAX_CREATORS_LEN {
        return Err(NftApiError::new("invalid_creators"));
    }
    let printable_supply = parse_positive_amount(&request.printable_supply_raw)?;
    let standard = parse_standard(&request.metadata_standard)?;
    plan_response(
        program_id,
        [signer(definition), signer(master)],
        &Message::NewDefinition {
            name: request.name,
            printable_supply,
            metadata: NftMetadata {
                standard,
                uri: request.uri,
                creators: request.creators,
            },
            master,
        },
    )
}

/// Root to `(holding, nft)`, which asks the definition. Signs: holding.
pub fn initialize_holding_plan(request: InitializeHoldingPlanRequest) -> NftResult {
    let program_id = parse_nft_program_id(&request.nft_program_id)?;
    let definition = parse_account_id(&request.definition_id)?;
    let holding = parse_account_id(&request.holding_target_id)?;
    plan_response(
        program_id,
        [signer(holding), declared(definition)],
        &Message::InitializeHolding { definition },
    )
}

/// Root to the sender's holding, which moves its whole value. Signs: sender. The recipient
/// must be a holding of the same NFT that holds nothing.
pub fn transfer_plan(request: TransferPlanRequest) -> NftResult {
    let program_id = parse_nft_program_id(&request.nft_program_id)?;
    let sender = parse_account_id(&request.sender_holding_id)?;
    let recipient = parse_account_id(&request.recipient_holding_id)?;
    plan_response(
        program_id,
        [signer(sender), declared(recipient)],
        &Message::Transfer { to: recipient },
    )
}

/// Root to the master, which prints one copy. Signs: master. The recipient must be a
/// holding of the same NFT that holds nothing.
pub fn print_plan(request: PrintPlanRequest) -> NftResult {
    let program_id = parse_nft_program_id(&request.nft_program_id)?;
    let master = parse_account_id(&request.master_holding_id)?;
    let recipient = parse_account_id(&request.recipient_holding_id)?;
    plan_response(
        program_id,
        [signer(master), declared(recipient)],
        &Message::PrintNft { to: recipient },
    )
}

/// Root to the holding, which lowers its definition's supply. Signs: holding.
pub fn burn_plan(request: BurnPlanRequest) -> NftResult {
    let program_id = parse_nft_program_id(&request.nft_program_id)?;
    let definition = parse_account_id(&request.definition_id)?;
    let holding = parse_account_id(&request.holding_id)?;
    let amount = parse_positive_amount(&request.amount_raw)?;
    plan_response(
        program_id,
        [signer(holding), declared(definition)],
        &Message::Burn { amount },
    )
}

fn parse_account_id(value: &str) -> Result<AccountId, NftApiError> {
    account_id_from_hex(value).ok_or_else(|| NftApiError::new("invalid_account_id"))
}

fn parse_standard(value: &str) -> Result<MetadataStandard, NftApiError> {
    let trimmed = value.trim();
    if trimmed.eq_ignore_ascii_case("simple") {
        Ok(MetadataStandard::Simple)
    } else if trimmed.eq_ignore_ascii_case("expanded") {
        Ok(MetadataStandard::Expanded)
    } else {
        Err(NftApiError::new("invalid_metadata_standard"))
    }
}

/// A decimal amount above zero: the program refuses a zero supply or burn.
fn parse_positive_amount(value: &Value) -> Result<u128, NftApiError> {
    let amount = parse_amount(value)?;
    if amount == 0 {
        return Err(NftApiError::new("bad_amount"));
    }
    Ok(amount)
}

fn parse_amount(value: &Value) -> Result<u128, NftApiError> {
    match value {
        Value::String(raw) => parse_amount_string(raw),
        Value::Number(raw) => raw
            .as_u64()
            .map(u128::from)
            .ok_or_else(|| NftApiError::new("bad_amount")),
        Value::Null | Value::Bool(_) | Value::Array(_) | Value::Object(_) => {
            Err(NftApiError::new("bad_amount"))
        }
    }
}

/// Also accepts the amount wrapped in quotes, as a CLI may pass it on.
fn parse_amount_string(value: &str) -> Result<u128, NftApiError> {
    let trimmed = value.trim();
    let normalized = trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(trimmed)
        .trim();
    if normalized.is_empty() || !normalized.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(NftApiError::new("bad_amount"));
    }
    normalized
        .parse::<u128>()
        .map_err(|_| NftApiError::new("bad_amount"))
}

/// The transaction for `lez_core`'s `send_generic_public_transaction`.
///
/// Every mention is the NFT program's actor on that account, and the first is the root.
/// `message` is the Borsh-encoded `nft_core::Message`, as an array of bytes.
fn plan_response<const N: usize>(
    program_id: AccountId,
    mentions: [Mention; N],
    message: &Message,
) -> NftResult {
    for (index, mention) in mentions.iter().enumerate() {
        if mentions[..index].iter().any(|other| other.id == mention.id) {
            return Err(NftApiError::new("duplicate_account_id"));
        }
    }
    let message = borsh::to_vec(message).map_err(|_| NftApiError::new("backend_error"))?;
    let program_id_hex = account_id_hex(program_id);
    Ok(json!({
        "programId": program_id_hex,
        "accountIds": mentions.iter().map(|mention| account_id_hex(mention.id)).collect::<Vec<_>>(),
        "rootMention": 0,
        "signingRequirements": mentions.iter().map(|mention| mention.signs).collect::<Vec<_>>(),
        "actorPrograms": vec![program_id_hex; N],
        "message": message,
    }))
}
