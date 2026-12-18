//! The TWAP oracle's client contracts for `oracle_module`: addresses, decoding and transaction
//! plans. Wallet and network I/O belong to the host.
#![deny(unsafe_op_in_unsafe_fn)]

mod account;
mod ffi;

pub mod api;

pub use account::{AccountRead, ActorStateEntry, WalletAccount};
pub use api::{
    create_current_tick_account_plan, create_price_accounts_plan, feed_addresses, feed_state,
    program_id, publish_price_plan, record_tick_plan, update_current_tick_plan,
    CreateCurrentTickAccountPlanRequest, CreatePriceAccountsPlanRequest, FeedAddressesRequest,
    FeedStateRequest, OracleApiError, OracleResponse, OracleResult, ProgramIdRequest,
    PublishPricePlanRequest, RecordTickPlanRequest, UpdateCurrentTickPlanRequest,
};
