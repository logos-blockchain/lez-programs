//! Requests: account ids are 64 lowercase hex characters, numbers decimal strings.

use serde::Deserialize;

use crate::account::AccountRead;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProgramIdRequest {
    /// The deployable binary, hex.
    pub elf: String,
}

/// A feed: a price source, and with `windowDurationMs` one of its windows.
///
/// Without `priceSourceProgramId` the source is a key, whose current-tick actor lives on its own
/// account. With it, the source is that program's actor on `priceSourceId` (an AMM pool), whose
/// current-tick actor is the program's PDA.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FeedAddressesRequest {
    pub oracle_program_id: String,
    pub price_source_id: String,
    #[serde(default)]
    pub price_source_program_id: Option<String>,
    #[serde(default)]
    pub window_duration_ms: Option<String>,
}

/// The feed's accounts as read. `observations` and `price` are required with a window.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FeedStateRequest {
    pub oracle_program_id: String,
    pub price_source_id: String,
    #[serde(default)]
    pub price_source_program_id: Option<String>,
    #[serde(default)]
    pub window_duration_ms: Option<String>,
    pub current_tick: AccountRead,
    #[serde(default)]
    pub observations: Option<AccountRead>,
    #[serde(default)]
    pub price: Option<AccountRead>,
}

/// A key source opens its feed.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateCurrentTickAccountPlanRequest {
    pub oracle_program_id: String,
    pub price_source_id: String,
    /// Q64.64.
    pub initial_price: String,
    pub current_tick: AccountRead,
}

/// A key source opens a window.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreatePriceAccountsPlanRequest {
    pub oracle_program_id: String,
    pub price_source_id: String,
    pub window_duration_ms: String,
    pub base_asset_id: String,
    pub quote_asset_id: String,
    pub current_tick: AccountRead,
    pub observations: AccountRead,
    pub price: AccountRead,
}

/// A key source reports its price.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateCurrentTickPlanRequest {
    pub oracle_program_id: String,
    pub price_source_id: String,
    /// Q64.64.
    pub price: String,
    pub current_tick: AccountRead,
}

/// Anyone records a tick, for a key or a program source.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecordTickPlanRequest {
    pub oracle_program_id: String,
    pub price_source_id: String,
    #[serde(default)]
    pub price_source_program_id: Option<String>,
    pub window_duration_ms: String,
    pub current_tick: AccountRead,
    pub observations: AccountRead,
}

/// Anyone publishes a window's price, for a key or a program source.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublishPricePlanRequest {
    pub oracle_program_id: String,
    pub price_source_id: String,
    #[serde(default)]
    pub price_source_program_id: Option<String>,
    pub window_duration_ms: String,
    pub current_tick: AccountRead,
    pub observations: AccountRead,
    pub price: AccountRead,
}
