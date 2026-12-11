use stablecoin_core::Message;

use super::{
    actors::Plan, decode::engine, parse_stablecoin_program_id, plan::parse_account_id,
    FreezeAuthorityPlanRequest, StablecoinApiError, StablecoinResult,
};

/// Plan an authorized freeze, including an already-frozen protocol.
pub fn freeze_plan(request: FreezeAuthorityPlanRequest) -> StablecoinResult {
    freeze_authority_plan(request, Message::Freeze)
}

/// Plan an authorized unfreeze, including an already-unfrozen protocol.
pub fn unfreeze_plan(request: FreezeAuthorityPlanRequest) -> StablecoinResult {
    freeze_authority_plan(request, Message::Unfreeze)
}

fn freeze_authority_plan(
    request: FreezeAuthorityPlanRequest,
    instruction: Message,
) -> StablecoinResult {
    let program_id = parse_stablecoin_program_id(&request.stablecoin_program_id)?;
    let authority = parse_account_id(&request.freeze_authority_id)?;
    let parameters = engine(program_id, &request.engine)?.parameters;
    if authority != parameters.freeze_authority_account_id {
        return Err(StablecoinApiError::new("freeze_authority_mismatch"));
    }
    let mut plan = Plan::new(authority, program_id, true);
    plan.engine(program_id);
    plan.message(instruction)
}
