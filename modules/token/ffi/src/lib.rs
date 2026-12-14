#![deny(unsafe_op_in_unsafe_fn)]

mod account;
mod ffi;

pub mod api;

pub use account::{AccountRead, ActorStateEntry, WalletAccount};
pub use api::{
    account_status, burn_plan, create_fungible_plan, decode_account, decode_definition,
    decode_holding, initialize_holding_plan, mint_plan, mint_with_authority_plan, program_id,
    set_authority_plan, set_authority_with_authority_plan, transfer_plan, BurnPlanRequest,
    CreateFungiblePlanRequest, DecodeAccountRequest, DecodeDefinitionRequest, DecodeHoldingRequest,
    InitializeHoldingPlanRequest, MintPlanRequest, MintWithAuthorityPlanRequest, ProgramIdRequest,
    SetAuthorityPlanRequest, SetAuthorityWithAuthorityPlanRequest, TokenApiError, TokenResponse,
    TokenResult, TransferPlanRequest,
};
