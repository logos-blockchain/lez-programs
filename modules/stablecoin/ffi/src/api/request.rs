use serde::Deserialize;
use serde_json::Value;

use crate::AccountRead;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProgramInfoRequest {
    #[serde(default)]
    pub stablecoin_program_id: Option<String>,
    #[serde(default)]
    pub elf: Option<String>,
    /// The account read at `stablecoin_program_id`: the deployed `ProgramHeader` that
    /// `elf` is checked against. Required with `elf`, ignored without it.
    #[serde(default)]
    pub program_header: Option<AccountRead>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DecodeProtocolParametersRequest {
    pub stablecoin_program_id: String,
    pub engine: AccountRead,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DecodeStabilityFeeAccumulatorRequest {
    pub stablecoin_program_id: String,
    pub engine: AccountRead,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PositionInfoRequest {
    pub stablecoin_program_id: String,
    pub owner_id: String,
    #[serde(default, deserialize_with = "zero_nonce")]
    pub position_nonce: (),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DecodePositionRequest {
    pub stablecoin_program_id: String,
    pub owner_id: String,
    #[serde(default, deserialize_with = "zero_nonce")]
    pub position_nonce: (),
    pub position: AccountRead,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DecodeRedemptionPriceStateRequest {
    pub stablecoin_program_id: String,
    pub engine: AccountRead,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CurrentGlobalStateRequest {
    pub stablecoin_program_id: String,
    pub engine: AccountRead,
    pub clock: AccountRead,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PositionHealthRequest {
    pub stablecoin_program_id: String,
    pub owner_id: String,
    #[serde(default, deserialize_with = "zero_nonce")]
    pub position_nonce: (),
    pub position: AccountRead,
    pub engine: AccountRead,
    pub clock: AccountRead,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RedemptionRateUpdateQuoteRequest {
    pub stablecoin_program_id: String,
    pub twap_oracle_program_id: Option<String>,
    pub engine: AccountRead,
    pub market_price_oracle: AccountRead,
    pub clock: AccountRead,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AccrueStabilityFeePlanRequest {
    pub stablecoin_program_id: String,
    pub engine: AccountRead,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateRedemptionRatePlanRequest {
    pub stablecoin_program_id: String,
    pub twap_oracle_program_id: Option<String>,
    pub engine: AccountRead,
    pub market_price_oracle: AccountRead,
    pub clock: AccountRead,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RefreshGlobalsPlanRequest {
    pub stablecoin_program_id: String,
    pub twap_oracle_program_id: Option<String>,
    pub engine: AccountRead,
    pub market_price_oracle: AccountRead,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InitializeProgramPlanRequest {
    pub stablecoin_program_id: String,
    pub twap_oracle_program_id: Option<String>,
    pub admin_id: String,
    pub freeze_authority_id: String,
    pub collateral_definition: AccountRead,
    pub market_price_oracle: AccountRead,
    pub initial_stability_fee_per_millisecond: Value,
    pub initial_controller_proportional_gain: Value,
    pub initial_controller_integral_gain: Value,
    pub initial_minimum_collateralization_ratio: Value,
    pub minimum_milliseconds_between_rate_updates: Value,
    pub maximum_oracle_price_age_milliseconds: Value,
    pub initial_redemption_price: Value,
    pub stablecoin_name: String,
    pub minimum_debt_amount: Value,
    pub debt_ceiling: Value,
    pub market_price_oracle_program_id: String,
    pub token_program_id: String,
    pub collateral_definition_id: String,
    pub market_price_oracle_id: String,
    pub engine: AccountRead,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OpenPositionPlanRequest {
    pub stablecoin_program_id: String,
    pub owner_id: String,
    #[serde(default, deserialize_with = "zero_nonce")]
    pub position_nonce: (),
    pub initial_collateral_amount: String,
    pub user_collateral_holding_id: String,
    pub user_collateral_holding: AccountRead,
    pub engine: AccountRead,
    pub position: AccountRead,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PositionAddressesRequest {
    pub stablecoin_program_id: String,
    pub owner_id: String,
    #[serde(default, deserialize_with = "zero_nonce")]
    pub position_nonce: (),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ClosePositionPlanRequest {
    pub stablecoin_program_id: String,
    pub owner_id: String,
    #[serde(default, deserialize_with = "zero_nonce")]
    pub position_nonce: (),
    pub position: AccountRead,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AdminPlanContext {
    pub stablecoin_program_id: String,
    pub admin_id: String,
    pub engine: AccountRead,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FreezeAuthorityPlanRequest {
    pub stablecoin_program_id: String,
    pub freeze_authority_id: String,
    pub engine: AccountRead,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SetStabilityFeePerMillisecondPlanRequest {
    #[serde(flatten)]
    pub context: AdminPlanContext,
    pub new_rate: Value,
    pub clock: AccountRead,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SetMinimumCollateralizationRatioPlanRequest {
    #[serde(flatten)]
    pub context: AdminPlanContext,
    pub new_ratio: Value,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SetControllerGainsPlanRequest {
    #[serde(flatten)]
    pub context: AdminPlanContext,
    pub new_proportional_gain: Value,
    pub new_integral_gain: Value,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SetTimingParametersPlanRequest {
    #[serde(flatten)]
    pub context: AdminPlanContext,
    pub new_minimum_milliseconds_between_rate_updates: Value,
    pub new_maximum_oracle_price_age_milliseconds: Value,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SetAdminPlanRequest {
    #[serde(flatten)]
    pub context: AdminPlanContext,
    pub new_admin_id: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SetFreezeAuthorityPlanRequest {
    #[serde(flatten)]
    pub context: AdminPlanContext,
    pub new_freeze_authority_id: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SetMarketPriceOraclePlanRequest {
    #[serde(flatten)]
    pub context: AdminPlanContext,
    pub twap_oracle_program_id: Option<String>,
    pub new_oracle_id: String,
    pub new_oracle_program_id: String,
    pub new_oracle: AccountRead,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DepositCollateralPlanRequest {
    pub stablecoin_program_id: String,
    pub owner_id: String,
    #[serde(default, deserialize_with = "zero_nonce")]
    pub position_nonce: (),
    pub amount: Value,
    pub user_collateral_holding_id: String,
    pub position: AccountRead,
    pub user_collateral_holding: AccountRead,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RepayDebtPlanRequest {
    pub stablecoin_program_id: String,
    pub owner_id: String,
    #[serde(default, deserialize_with = "zero_nonce")]
    pub position_nonce: (),
    pub amount: Value,
    pub user_stablecoin_holding_id: String,
    pub position: AccountRead,
    pub user_stablecoin_holding: AccountRead,
    pub engine: AccountRead,
    pub clock: AccountRead,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WithdrawCollateralPlanRequest {
    pub stablecoin_program_id: String,
    pub owner_id: String,
    #[serde(default, deserialize_with = "zero_nonce")]
    pub position_nonce: (),
    pub amount: Value,
    pub user_collateral_holding_id: String,
    pub position: AccountRead,
    pub vault: Option<AccountRead>,
    pub user_collateral_holding: Option<AccountRead>,
    pub engine: AccountRead,
    pub clock: Option<AccountRead>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GenerateDebtPlanRequest {
    pub stablecoin_program_id: String,
    pub owner_id: String,
    #[serde(default, deserialize_with = "zero_nonce")]
    pub position_nonce: (),
    pub amount: Value,
    pub user_stablecoin_holding_id: String,
    pub position: AccountRead,
    pub stablecoin_definition: AccountRead,
    pub user_stablecoin_holding: AccountRead,
    pub engine: AccountRead,
    pub clock: AccountRead,
}

/// Atomically replace both borrowing limits, in raw stablecoin atomic units.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SetDebtLimitsPlanRequest {
    #[serde(flatten)]
    pub context: AdminPlanContext,
    pub minimum_debt_amount: Value,
    pub debt_ceiling: Value,
}

// Older callers may explicitly select position zero. Reject any other selector:
// accepting it would operate on a different position than the caller requested.
fn zero_nonce<'de, D: serde::Deserializer<'de>>(d: D) -> Result<(), D::Error> {
    let value = String::deserialize(d)?;
    if value.parse::<u64>() == Ok(0) && value.bytes().all(|b| b.is_ascii_digit()) {
        Ok(())
    } else {
        Err(serde::de::Error::custom("only one position per owner"))
    }
}
