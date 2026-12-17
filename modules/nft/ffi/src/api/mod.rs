//! Transport-independent NFT client operations.

mod decode;
mod plan;
mod request;

#[cfg(test)]
mod tests;

use std::{error::Error, fmt};

pub use decode::{account_status, decode_account, decode_definition, decode_holding};
pub use plan::{
    burn_plan, create_nft_plan, initialize_holding_plan, print_plan, program_id, transfer_plan,
};
pub use request::{
    BurnPlanRequest, CreateNftPlanRequest, DecodeAccountRequest, DecodeDefinitionRequest,
    DecodeHoldingRequest, InitializeHoldingPlanRequest, PrintPlanRequest, ProgramIdRequest,
    TransferPlanRequest,
};
use serde_json::Value;

use crate::account::account_id_from_hex;

pub type NftResponse = Value;
pub type NftResult = Result<NftResponse, NftApiError>;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NftApiError {
    code: &'static str,
}

impl NftApiError {
    #[must_use]
    pub const fn new(code: &'static str) -> Self {
        Self { code }
    }

    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.code
    }
}

impl fmt::Display for NftApiError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code)
    }
}

impl Error for NftApiError {}

/// The NFT program's account id: the header account it was deployed to.
fn parse_nft_program_id(value: &str) -> Result<lee_core::account::AccountId, NftApiError> {
    account_id_from_hex(value).ok_or_else(|| NftApiError::new("bad_request"))
}
