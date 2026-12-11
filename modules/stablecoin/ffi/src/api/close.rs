use stablecoin_core::Message;

use super::{
    actors::Plan, parse_stablecoin_program_id, plan::parse_account_id,
    position::validated_position, ClosePositionPlanRequest, StablecoinApiError, StablecoinResult,
};

pub fn close_position_plan(request: ClosePositionPlanRequest) -> StablecoinResult {
    let program = parse_stablecoin_program_id(&request.stablecoin_program_id)?;
    let owner = parse_account_id(&request.owner_id)?;
    let position = validated_position(program, owner, &request.position)?;
    if position.normalized_debt_amount != 0 {
        return Err(StablecoinApiError::new("position_has_debt"));
    }
    if position.collateral_amount != 0 {
        return Err(StablecoinApiError::new("position_has_collateral"));
    }

    Plan::new(owner, program, true).message(Message::ClosePosition)
}
