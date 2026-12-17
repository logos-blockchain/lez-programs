//! Committed AMM operations. Token movements also emit the token program's events.

use borsh::{BorshDeserialize, BorshSerialize};
use lee_core::{account::AccountId, program::ProgramEvent};

/// Event name used by both the runtime selector and the actor IDL generator.
#[cfg_attr(feature = "idl", spel_attrs::event)]
pub trait AmmEvent: BorshSerialize {
    const NAME: &'static str;
}

/// The runtime records only the AMM's program id with an event, so each one names the account it
/// is about: a pool event its pool, a config event its config.
#[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Event {
    /// Links the config to the `(owner, nonce)` namespace it was derived from.
    ConfigInitialized {
        config: AccountId,
        owner: AccountId,
        nonce: [u8; 32],
    },
    AuthorityChanged {
        config: AccountId,
        authority: AccountId,
    },
    /// Links the pool to its config and token pair; later pool events carry only the pool.
    PoolCreated {
        pool: AccountId,
        config: AccountId,
        token_a: AccountId,
        token_b: AccountId,
        amount_a: u128,
        amount_b: u128,
        liquidity: u128,
    },
    LiquidityAdded {
        pool: AccountId,
        amount_a: u128,
        amount_b: u128,
        liquidity: u128,
    },
    LiquidityRemoved {
        pool: AccountId,
        amount_a: u128,
        amount_b: u128,
        liquidity: u128,
    },
    Swapped {
        pool: AccountId,
        token_in: AccountId,
        amount_in: u128,
        amount_out: u128,
        protocol_fee: u128,
    },
    ReservesSynced {
        pool: AccountId,
        reserve_a: u128,
        reserve_b: u128,
    },
    ProtocolFeesWithdrawn {
        config: AccountId,
        token: AccountId,
        destination: AccountId,
        amount: u128,
    },
}

impl AmmEvent for Event {
    const NAME: &'static str = "Event";
}

impl Event {
    #[must_use]
    pub fn to_program_event(&self) -> ProgramEvent {
        use risc0_zkvm::sha::{Impl, Sha256};
        let hash = Impl::hash_bytes(format!("amm::{}", Self::NAME).as_bytes());
        let (selector, _) = hash.as_bytes().split_at(8);
        ProgramEvent {
            selector: selector.try_into().expect("eight selector bytes"),
            data: borsh::to_vec(self).expect("borsh serialization is infallible"),
        }
    }
}
