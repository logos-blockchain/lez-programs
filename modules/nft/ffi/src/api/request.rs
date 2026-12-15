use serde::Deserialize;
use serde_json::Value;

use crate::account::AccountRead;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProgramIdRequest {
    pub elf: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DecodeDefinitionRequest {
    pub nft_program_id: String,
    pub definition: AccountRead,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DecodeHoldingRequest {
    pub nft_program_id: String,
    pub holding: AccountRead,
}

/// Also the request of `account_status`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DecodeAccountRequest {
    pub nft_program_id: String,
    pub account: AccountRead,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CreateNftPlanRequest {
    pub nft_program_id: String,
    pub definition_target_id: String,
    pub master_target_id: String,
    pub name: String,
    pub printable_supply_raw: Value,
    /// `Simple` or `Expanded`, any case.
    pub metadata_standard: String,
    pub uri: String,
    pub creators: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InitializeHoldingPlanRequest {
    pub nft_program_id: String,
    pub definition_id: String,
    pub holding_target_id: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TransferPlanRequest {
    pub nft_program_id: String,
    pub sender_holding_id: String,
    pub recipient_holding_id: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PrintPlanRequest {
    pub nft_program_id: String,
    pub master_holding_id: String,
    pub recipient_holding_id: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BurnPlanRequest {
    pub nft_program_id: String,
    pub definition_id: String,
    pub holding_id: String,
    pub amount_raw: Value,
}
