use amm_core::{
    compute_liquidity_token_pda, compute_liquidity_token_pda_seed, compute_lp_lock_holding_pda,
    compute_lp_lock_holding_pda_seed, compute_pool_pda, compute_pool_pda_seed, compute_vault_pda,
    compute_vault_pda_seed, event::Event, isqrt_product, spot_price_q64_64, AmmConfig, AmmState,
    Internal, Message, PoolDefinition, MINIMUM_LIQUIDITY,
};
use lee_core::{
    account::Actor,
    program::{ReceiveInput, Response, SyncMessage},
};
use program_revert::{require, require_eq, require_ne, revert, INVALID_INPUT};
use token_core::Message as TokenMessage;
use twap_oracle_core::Message as OracleMessage;

use crate::settlement::{oracle_call, set_pool, token_call};

pub(crate) fn forward(input: &ReceiveInput, state: Option<AmmState>, request: Message) -> Response {
    let Some(AmmState::Config(terms)) = state else {
        revert!(INVALID_INPUT, "pool creation goes to an initialized config");
    };
    let Message::NewDefinition {
        config,
        definition_token_a_id: a,
        definition_token_b_id: b,
        user_holding_a,
        user_holding_b,
        user_holding_lp,
        deadline,
        ..
    } = request
    else {
        unreachable!("pool creation")
    };
    require_eq!(
        INVALID_INPUT,
        config,
        input.receiver.account_id,
        "pool config does not match receiver"
    );
    let pool = compute_pool_pda(input.receiver.program_account_id, config, a, b);
    let token_program_id = terms.token_program_id;
    let grants = [user_holding_a, user_holding_b, user_holding_lp]
        .map(|holding| Actor::new(holding, token_program_id))
        .into_iter()
        .filter(|actor| input.grants.contains(actor));
    let response = Response::keep_state().send(
        SyncMessage::new(
            crate::actor(input, pool),
            &Internal::NewPool {
                request: Box::new(request),
                terms,
            },
        )
        .with_pda_seeds([compute_pool_pda_seed(config, a, b)])
        .with_grants(grants),
    );
    crate::reads::with_deadline(response, deadline)
}

pub(crate) fn execute(
    input: &ReceiveInput,
    state: Option<AmmState>,
    request: Message,
    config: &AmmConfig,
) -> Response {
    require!(INVALID_INPUT, state.is_none(), "pool already exists");
    let Message::NewDefinition {
        config: config_id,
        user_holding_a,
        user_holding_b,
        user_holding_lp,
        token_a_amount,
        token_b_amount,
        definition_token_a_id: token_a,
        definition_token_b_id: token_b,
        ..
    } = request
    else {
        unreachable!("new pool request")
    };
    require_ne!(
        INVALID_INPUT,
        token_a,
        token_b,
        "cannot pool a token with itself"
    );
    require!(
        INVALID_INPUT,
        token_a_amount != 0 && token_b_amount != 0,
        "initial amounts must be nonzero"
    );
    let program = input.receiver.program_account_id;
    let pool_id = input.receiver.account_id;
    require_eq!(
        INVALID_INPUT,
        pool_id,
        compute_pool_pda(program, config_id, token_a, token_b),
        "pool does not match config and token pair"
    );
    let supply = isqrt_product(token_a_amount, token_b_amount);
    require!(
        INVALID_INPUT,
        supply > MINIMUM_LIQUIDITY,
        "initial liquidity must exceed minimum liquidity lock"
    );
    let pool = PoolDefinition {
        config_id,
        token_program_id: config.token_program_id,
        twap_oracle_program_id: config.twap_oracle_program_id,
        swap_fee_bps: config.swap_fee_bps,
        protocol_fee_bps: config.protocol_fee_bps,
        definition_token_a_id: token_a,
        definition_token_b_id: token_b,
        vault_a_id: compute_vault_pda(program, pool_id, token_a),
        vault_b_id: compute_vault_pda(program, pool_id, token_b),
        liquidity_pool_id: compute_liquidity_token_pda(program, pool_id),
        liquidity_pool_supply: supply,
        reserve_a: token_a_amount,
        reserve_b: token_b_amount,
    };
    let lock = compute_lp_lock_holding_pda(program, pool_id);
    let mut response = Response::keep_state();
    for (vault, definition) in [(pool.vault_a_id, token_a), (pool.vault_b_id, token_b)] {
        response = response.send(token_call(
            config,
            vault,
            &TokenMessage::InitializeHolding { definition },
            Some(compute_vault_pda_seed(pool_id, definition)),
        ));
    }
    for token in [token_a, token_b] {
        let seed = amm_core::compute_protocol_fee_pda_seed(config_id, token);
        let holding = amm_core::compute_protocol_fee_pda(program, config_id, token);
        response = response.send(token_call(
            config,
            holding,
            &TokenMessage::InitializeHolding { definition: token },
            Some(seed),
        ));
    }
    let initial_lp = Actor::new(user_holding_lp, config.token_program_id);
    // The initial LP holding signs the definition's InitHolding and the transfer into the
    // permanent lock. No lock seed is ever granted to a debit operation.
    response = response
        .send(
            token_call(
                config,
                pool.liquidity_pool_id,
                &TokenMessage::NewDefinition {
                    name: "LP Token".to_owned(),
                    total_supply: supply,
                    mint_authority: Some(pool.liquidity_pool_id),
                    holding: user_holding_lp,
                },
                Some(compute_liquidity_token_pda_seed(pool_id)),
            )
            .with_grants(input.grants.get(&initial_lp).copied()),
        )
        .send(token_call(
            config,
            lock,
            &TokenMessage::InitializeHolding {
                definition: pool.liquidity_pool_id,
            },
            Some(compute_lp_lock_holding_pda_seed(pool_id)),
        ))
        .send(
            token_call(
                config,
                user_holding_lp,
                &TokenMessage::Transfer {
                    to: lock,
                    amount: MINIMUM_LIQUIDITY,
                },
                None,
            )
            .with_lent_grant(input),
        )
        .send(
            token_call(
                config,
                user_holding_a,
                &TokenMessage::Transfer {
                    to: pool.vault_a_id,
                    amount: token_a_amount,
                },
                None,
            )
            .with_lent_grant(input),
        )
        .send(
            token_call(
                config,
                user_holding_b,
                &TokenMessage::Transfer {
                    to: pool.vault_b_id,
                    amount: token_b_amount,
                },
                None,
            )
            .with_lent_grant(input),
        )
        .send(oracle_call(
            input,
            config,
            &OracleMessage::CreateCurrentTickAccount {
                initial_price: spot_price_q64_64(token_a_amount, token_b_amount),
            },
        ))
        .event(
            Event::PoolCreated {
                pool: pool_id,
                config: config_id,
                token_a,
                token_b,
                amount_a: token_a_amount,
                amount_b: token_b_amount,
                liquidity: supply,
            }
            .to_program_event(),
        );
    set_pool(pool, response)
}
