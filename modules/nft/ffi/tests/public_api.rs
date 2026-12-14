use nft_ffi::{
    account_status, burn_plan, create_nft_plan, decode_definition, print_plan, transfer_plan,
    BurnPlanRequest, CreateNftPlanRequest, DecodeAccountRequest, DecodeDefinitionRequest,
    NftResult, PrintPlanRequest, TransferPlanRequest,
};

#[test]
fn crate_root_reexports_nft_surface() {
    let _decode: fn(DecodeDefinitionRequest) -> NftResult = decode_definition;
    let _status: fn(DecodeAccountRequest) -> NftResult = account_status;
    let _create: fn(CreateNftPlanRequest) -> NftResult = create_nft_plan;
    let _transfer: fn(TransferPlanRequest) -> NftResult = transfer_plan;
    let _print: fn(PrintPlanRequest) -> NftResult = print_plan;
    let _burn: fn(BurnPlanRequest) -> NftResult = burn_plan;
}
