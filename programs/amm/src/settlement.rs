use amm_core::{AmmConfig, AmmState, PoolDefinition};
use lee_core::{
    account::{AccountId, Actor},
    program::{PdaSeed, ReceiveInput, Response, SyncMessage},
};
use twap_oracle_core::{compute_current_tick_account_pda_seed, Message as OracleMessage};

/// The token and oracle deployments a config fixes and each of its pools copies.
pub(crate) trait Deployment {
    fn token_program_id(&self) -> AccountId;
    fn twap_oracle_program_id(&self) -> AccountId;
}

impl Deployment for AmmConfig {
    fn token_program_id(&self) -> AccountId {
        self.token_program_id
    }

    fn twap_oracle_program_id(&self) -> AccountId {
        self.twap_oracle_program_id
    }
}

impl Deployment for PoolDefinition {
    fn token_program_id(&self) -> AccountId {
        self.token_program_id
    }

    fn twap_oracle_program_id(&self) -> AccountId {
        self.twap_oracle_program_id
    }
}

pub(crate) fn token_call(
    config: &impl Deployment,
    account: AccountId,
    message: &token_core::Message,
    seed: Option<PdaSeed>,
) -> SyncMessage {
    SyncMessage::new(Actor::new(account, config.token_program_id()), message).with_pda_seeds(seed)
}

pub(crate) fn oracle_call(
    input: &ReceiveInput,
    config: &impl Deployment,
    message: &OracleMessage,
) -> SyncMessage {
    let seed = compute_current_tick_account_pda_seed(input.receiver.account_id);
    let tick = AccountId::for_public_pda(&input.receiver.program_account_id, &seed);
    // Admit the tick PDA at creation. Subsequent calls authenticate the sending pool actor.
    let admission =
        matches!(message, OracleMessage::CreateCurrentTickAccount { .. }).then_some(seed);
    SyncMessage::new(Actor::new(tick, config.twap_oracle_program_id()), message)
        .with_pda_seeds(admission)
}

pub(crate) fn pool(input: &ReceiveInput, pool: PoolDefinition, response: Response) -> Response {
    let price = amm_core::spot_price_q64_64(pool.reserve_a, pool.reserve_b);
    let response = response.send(oracle_call(
        input,
        &pool,
        &OracleMessage::UpdateCurrentTick { price },
    ));
    set_pool(pool, response)
}

/// Publish the pool state before dispatching the transaction's token and oracle messages.
pub(crate) fn set_pool(pool: PoolDefinition, mut response: Response) -> Response {
    response.post_state = Some(AmmState::Pool(Box::new(pool)).encode().into());
    response
}
