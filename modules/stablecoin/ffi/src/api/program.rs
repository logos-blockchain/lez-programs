use clock_core::clock_actor;
use lee_core::{
    account::{AccountId, Actor},
    program::{ProgramHeader, ProgramId, PROGRAM_LOADER_ACCOUNT_ID},
};
use program_loader_core::LoaderActorState;
use risc0_binfmt::ProgramBinary;
use serde_json::{json, Map, Value};
use stablecoin_core::{
    compute_engine_pda, compute_stablecoin_definition_pda, compute_surplus_holding_pda,
};

use super::{
    parse_stablecoin_program_id, ProgramInfoRequest, StablecoinApiError, StablecoinResult,
};
use crate::account::{account_id_hex, AccountRead};

/// Resolves the stablecoin program and its singleton PDAs.
///
/// Since LEZ v0.2.5 a program lives at the account its `program_loader` header was
/// deployed to, chosen at deploy time, so only `stablecoinProgramId` names it. An
/// optional `elf` is checked against the bytecode deployed there: its ImageID must
/// equal the `image_id` of the header in `programHeader`. The ImageID is reported as
/// `imageIdHex` (empty without a binary) and never used as an address.
pub fn program_info(request: ProgramInfoRequest) -> StablecoinResult {
    let program_id = request
        .stablecoin_program_id
        .as_deref()
        .map(parse_stablecoin_program_id)
        .transpose()?
        .ok_or_else(|| StablecoinApiError::new("config_missing"))?;

    let image_id = match request.elf.as_deref() {
        None => None,
        Some(elf) => {
            let image_id = image_id_from_binary(elf)?;
            let header = request
                .program_header
                .as_ref()
                .ok_or_else(|| StablecoinApiError::new("program_header_unavailable"))?;
            if deployed_image_id(header, program_id)? != image_id {
                return Err(StablecoinApiError::new("program_binary_mismatch"));
            }
            Some(image_id)
        }
    };

    let mut value = program_info_value(program_id);
    value["imageIdHex"] = json!(image_id
        .map(|id| hex::encode(id.map(u32::to_le_bytes).concat()))
        .unwrap_or_default());
    Ok(value)
}

/// The image ID computed from the deployable binary.
fn image_id_from_binary(value: &str) -> Result<ProgramId, StablecoinApiError> {
    let bytes =
        hex::decode(value).map_err(|_| StablecoinApiError::new("invalid_program_binary"))?;
    let binary = ProgramBinary::decode(&bytes)
        .map_err(|_| StablecoinApiError::new("invalid_program_binary"))?;
    let image_id: ProgramId = binary
        .compute_image_id()
        .map(Into::into)
        .map_err(|_| StablecoinApiError::new("invalid_program_binary"))?;
    Ok(image_id)
}

/// The ImageID of the bytecode deployed at `program_id`, from its header account.
fn deployed_image_id(
    header: &AccountRead,
    program_id: AccountId,
) -> Result<ProgramId, StablecoinApiError> {
    let unavailable = || StablecoinApiError::new("program_header_unavailable");
    let bytes = header
        .state(Actor::new(program_id, PROGRAM_LOADER_ACCOUNT_ID))
        .map_err(|_| unavailable())?;
    Ok(ProgramHeader::from_loader_actor_state(&bytes)
        .ok_or_else(unavailable)?
        .image_id)
}

fn program_info_value(program_id: AccountId) -> Value {
    let mut result = Map::new();
    insert_id(&mut result, "programId", "programIdHex", program_id);
    insert_id(
        &mut result,
        "engineId",
        "engineIdHex",
        compute_engine_pda(program_id),
    );
    insert_id(
        &mut result,
        "stablecoinDefinitionId",
        "stablecoinDefinitionIdHex",
        compute_stablecoin_definition_pda(program_id),
    );
    insert_id(
        &mut result,
        "surplusHoldingId",
        "surplusHoldingIdHex",
        compute_surplus_holding_pda(program_id),
    );
    insert_id(
        &mut result,
        "clockId",
        "clockIdHex",
        clock_actor().account_id,
    );
    Value::Object(result)
}

fn insert_id(
    result: &mut Map<String, Value>,
    base58_key: &str,
    hex_key: &str,
    account_id: AccountId,
) {
    result.insert(base58_key.to_owned(), json!(account_id.to_string()));
    result.insert(hex_key.to_owned(), json!(account_id_hex(account_id)));
}
