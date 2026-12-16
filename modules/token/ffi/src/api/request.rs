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
    pub token_program_id: String,
    pub definition: AccountRead,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DecodeHoldingRequest {
    pub token_program_id: String,
    pub holding: AccountRead,
}

/// Also the request of `account_status`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DecodeAccountRequest {
    pub token_program_id: String,
    pub account: AccountRead,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CreateFungiblePlanRequest {
    pub token_program_id: String,
    pub definition_target_id: String,
    pub holding_target_id: String,
    pub name: String,
    pub total_supply_raw: Value,
    pub mint_authority: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InitializeHoldingPlanRequest {
    pub token_program_id: String,
    pub definition_id: String,
    pub holding_target_id: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TransferPlanRequest {
    pub token_program_id: String,
    pub sender_holding_id: String,
    pub recipient_holding_id: String,
    pub amount_raw: Value,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BurnPlanRequest {
    pub token_program_id: String,
    pub definition_id: String,
    pub holding_id: String,
    pub amount_raw: Value,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MintPlanRequest {
    pub token_program_id: String,
    pub definition_id: String,
    pub holding_id: String,
    pub amount_raw: Value,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MintWithAuthorityPlanRequest {
    pub token_program_id: String,
    pub definition_id: String,
    pub holding_id: String,
    pub authority_id: String,
    pub amount_raw: Value,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SetAuthorityPlanRequest {
    pub token_program_id: String,
    pub definition_id: String,
    pub new_authority: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SetAuthorityWithAuthorityPlanRequest {
    pub token_program_id: String,
    pub definition_id: String,
    pub authority_id: String,
    pub new_authority: String,
}
