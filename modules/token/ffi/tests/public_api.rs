use token_ffi::{
    account_status, burn_plan, create_fungible_plan, decode_definition, transfer_plan,
    BurnPlanRequest, CreateFungiblePlanRequest, DecodeAccountRequest, DecodeDefinitionRequest,
    TokenResult, TransferPlanRequest,
};

#[test]
fn crate_root_reexports_token_surface() {
    let _decode: fn(DecodeDefinitionRequest) -> TokenResult = decode_definition;
    let _status: fn(DecodeAccountRequest) -> TokenResult = account_status;
    let _create: fn(CreateFungiblePlanRequest) -> TokenResult = create_fungible_plan;
    let _transfer: fn(TransferPlanRequest) -> TokenResult = transfer_plan;
    let _burn: fn(BurnPlanRequest) -> TokenResult = burn_plan;
}
