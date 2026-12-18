//! Transport-independent TWAP oracle client operations: addresses, decoding and transaction
//! plans. No wallet or network access.

mod decode;
pub mod numeric;
mod plan;
mod request;

#[cfg(test)]
mod tests;

use std::{error::Error, fmt};

pub use decode::{feed_addresses, feed_state};
use lee_core::account::{AccountId, Actor};
pub use plan::{
    create_current_tick_account_plan, create_price_accounts_plan, program_id, publish_price_plan,
    record_tick_plan, update_current_tick_plan,
};
pub use request::{
    CreateCurrentTickAccountPlanRequest, CreatePriceAccountsPlanRequest, FeedAddressesRequest,
    FeedStateRequest, ProgramIdRequest, PublishPricePlanRequest, RecordTickPlanRequest,
    UpdateCurrentTickPlanRequest,
};
use serde_json::Value;
use twap_oracle_core::{
    compute_oracle_price_account_pda, compute_price_observations_pda, OracleState, PriceSource,
    OBSERVATIONS_CAPACITY,
};

use crate::account::{account_id_from_hex, program_state, AccountRead, ReadError};

pub type OracleResponse = Value;
pub type OracleResult = Result<OracleResponse, OracleApiError>;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OracleApiError {
    code: &'static str,
}

impl OracleApiError {
    #[must_use]
    pub const fn new(code: &'static str) -> Self {
        Self { code }
    }

    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.code
    }
}

impl fmt::Display for OracleApiError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code)
    }
}

impl Error for OracleApiError {}

/// A price source's feed under a deployed oracle, and optionally one of its windows.
struct Feed {
    program: AccountId,
    source: PriceSource,
    window: Option<u64>,
}

impl Feed {
    fn parse(
        program: &str,
        source: &str,
        source_program: Option<&str>,
        window: Option<&str>,
    ) -> Result<Self, OracleApiError> {
        let program = parse_account_id(program, "invalid_program_id")?;
        let account = parse_account_id(source, "invalid_account_id")?;
        let source = match source_program {
            None => PriceSource::Key(account),
            Some(source_program) => PriceSource::program(Actor::new(
                account,
                parse_account_id(source_program, "invalid_account_id")?,
            )),
        };
        let window = window.map(parse_window).transpose()?;
        Ok(Self {
            program,
            source,
            window,
        })
    }

    fn current_tick(&self) -> AccountId {
        self.source.current_tick_account_id()
    }

    /// The window's observations and price accounts, if the feed names a window.
    fn window_accounts(&self) -> Option<(AccountId, AccountId)> {
        self.window.map(|window| {
            (
                compute_price_observations_pda(self.program, self.current_tick(), window),
                compute_oracle_price_account_pda(self.program, self.current_tick(), window),
            )
        })
    }

    fn require_window(&self) -> Result<(u64, AccountId, AccountId), OracleApiError> {
        let window = self
            .window
            .ok_or_else(|| OracleApiError::new("bad_request"))?;
        let (observations, price) = self
            .window_accounts()
            .ok_or_else(|| OracleApiError::new("bad_request"))?;
        Ok((window, observations, price))
    }

    fn actor(&self, account_id: AccountId) -> Actor {
        Actor::new(account_id, self.program)
    }

    /// The oracle's state on `expected`, as `read` reports it; `None` when it has none.
    fn state(
        &self,
        read: &AccountRead,
        expected: AccountId,
    ) -> Result<Option<OracleState>, OracleApiError> {
        let (id, bytes) = program_state(read, self.program).map_err(|error| match error {
            ReadError::Failed => OracleApiError::new("account_read_failed"),
            ReadError::Malformed => OracleApiError::new("bad_request"),
        })?;
        if id != expected {
            return Err(OracleApiError::new("bad_request"));
        }
        bytes
            .map(|bytes| {
                // Not `OracleState::decode`: that panics on bytes it can't decode.
                borsh::from_slice::<OracleState>(&bytes)
                    .map_err(|_| OracleApiError::new("invalid_account_data"))
            })
            .transpose()
    }
}

/// A window of at least `OBSERVATIONS_CAPACITY` milliseconds: the program's own minimum, for a
/// sampling interval of a millisecond or more.
fn parse_window(value: &str) -> Result<u64, OracleApiError> {
    let window = numeric::parse_u64(value)?;
    if window < u64::from(OBSERVATIONS_CAPACITY) {
        return Err(OracleApiError::new("invalid_window"));
    }
    Ok(window)
}

/// A non-zero account id.
fn parse_account_id(value: &str, error: &'static str) -> Result<AccountId, OracleApiError> {
    account_id_from_hex(value)
        .filter(|id| *id != AccountId::new([0; 32]))
        .ok_or_else(|| OracleApiError::new(error))
}
