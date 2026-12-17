//! Events, emitted by the actor whose state changed. The indexer records the emitting
//! program, not the account, so every event names its accounts.

use borsh::{BorshDeserialize, BorshSerialize};
use lee_core::{account::AccountId, program::ProgramEvent};
use risc0_zkvm::sha::{Impl, Sha256 as _};

use crate::PriceSource;

#[cfg_attr(feature = "idl", spel_attrs::event)]
pub trait OracleEvent: BorshSerialize {
    const NAME: &'static str;

    #[must_use]
    fn to_program_event(&self) -> ProgramEvent {
        ProgramEvent {
            selector: selector(Self::NAME),
            data: borsh::to_vec(self).expect("borsh serialization is infallible"),
        }
    }
}

/// `sha256("twap_oracle::<name>")[..8]`, the LEZ selector convention.
#[must_use]
pub fn selector(name: &str) -> [u8; 8] {
    let digest = Impl::hash_bytes(format!("twap_oracle::{name}").as_bytes());
    *digest
        .as_bytes()
        .first_chunk::<8>()
        .expect("a sha256 digest has 32 bytes")
}

/// Emitted by the new current-tick actor.
#[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct CurrentTickAccountCreated {
    pub current_tick: AccountId,
    pub source: PriceSource,
    pub tick: i32,
}

impl OracleEvent for CurrentTickAccountCreated {
    const NAME: &'static str = "CurrentTickAccountCreated";
}

/// Emitted by the current-tick actor once it sent both creations.
#[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct PriceAccountsCreated {
    pub current_tick: AccountId,
    pub window_duration: u64,
    pub price_observations: AccountId,
    pub oracle_price: AccountId,
}

impl OracleEvent for PriceAccountsCreated {
    const NAME: &'static str = "PriceAccountsCreated";
}

/// Emitted by the observations actor when it records a tick.
#[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Recorded {
    pub price_observations: AccountId,
    pub window_duration: u64,
    pub timestamp: u64,
    /// The clamped tick, as recorded.
    pub tick: i32,
}

impl OracleEvent for Recorded {
    const NAME: &'static str = "Recorded";
}

/// Emitted by the observations actor when a clock behind its newest entry makes it drop the
/// entries dated after the clock. The history they held is lost.
#[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Reanchored {
    pub price_observations: AccountId,
    pub window_duration: u64,
    /// The clock the buffer re-anchored at.
    pub timestamp: u64,
    /// The entries dropped.
    pub dropped: u64,
    /// The entries left; 1 when every entry was dropped and the buffer restarted at `timestamp`.
    pub kept: u64,
}

impl OracleEvent for Reanchored {
    const NAME: &'static str = "Reanchored";
}

/// Emitted by the price actor when it takes a new price.
#[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Published {
    pub oracle_price: AccountId,
    pub window_duration: u64,
    pub price: u128,
    pub timestamp: u64,
}

impl OracleEvent for Published {
    const NAME: &'static str = "Published";
}
