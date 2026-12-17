use clock_core::{clock_actor, ClockAccountData};
use lee_core::account::{AccountId, Actor};
use stablecoin_core::{
    compute_engine_pda, Engine, ProtocolParameters, RedemptionPriceState, StabilityFeeAccumulator,
    StablecoinState, FIXED_POINT_ONE,
};

use crate::{account::account_id_hex, AccountRead, WalletAccount, WalletActorState};

pub const PROGRAM: AccountId = id(0x11);
pub const TOKEN: AccountId = id(0x22);
pub const ORACLE: AccountId = id(0x33);
pub const fn id(seed: u8) -> AccountId {
    AccountId::new([seed; 32])
}
pub fn read(actor: Actor, data: Vec<u8>) -> AccountRead {
    AccountRead {
        id: account_id_hex(actor.account_id),
        status: "ok".into(),
        account: Some(WalletAccount {
            exists: None,
            nonce: "0".into(),
            actor_states: vec![WalletActorState {
                program: account_id_hex(actor.program_account_id),
                data: hex::encode(data),
            }],
        }),
    }
}
pub fn clock(now: u64) -> AccountRead {
    read(
        clock_actor(),
        ClockAccountData {
            block_id: 1,
            timestamp: now,
        }
        .to_bytes(),
    )
}
pub fn engine_read(engine: Engine) -> AccountRead {
    read(
        Actor::new(compute_engine_pda(PROGRAM), PROGRAM),
        StablecoinState::Engine(engine).encode(),
    )
}
pub fn engine() -> Engine {
    Engine {
        parameters: ProtocolParameters {
            admin_account_id: id(1),
            freeze_authority_account_id: id(2),
            token_program_id: TOKEN,
            stablecoin_definition_id: stablecoin_core::compute_stablecoin_definition_pda(PROGRAM),
            collateral_definition_id: id(4),
            market_price_oracle_id: id(5),
            market_price_oracle_program_id: ORACLE,
            stability_fee_per_millisecond: FIXED_POINT_ONE,
            controller_proportional_gain: 0,
            controller_integral_gain: 0,
            minimum_collateralization_ratio: FIXED_POINT_ONE * 11 / 10,
            minimum_milliseconds_between_rate_updates: 50,
            maximum_oracle_price_age_milliseconds: 50,
            is_frozen: false,
            minimum_debt_amount: 1,
            debt_ceiling: u128::MAX,
        },
        fee: StabilityFeeAccumulator {
            accumulated_rate_at_last_accrual: FIXED_POINT_ONE,
            last_accrued_at: 1000,
            total_normalized_debt: 0,
        },
        redemption: RedemptionPriceState {
            redemption_price_at_last_update: FIXED_POINT_ONE,
            redemption_rate_per_millisecond: FIXED_POINT_ONE,
            controller_integral_term: 0,
            last_updated_at: 1000,
        },
        pending: None,
    }
}
