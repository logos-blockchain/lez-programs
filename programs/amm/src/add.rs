use amm_core::{compute_liquidity_token_pda_seed, event::Event, mul_div_floor, Message, Pending};
use lee_core::program::{ReceiveInput, Response};
use program_revert::{require, UnwrapOrRevert as _, ARITHMETIC, INVALID_INPUT};
use token_core::Message as TokenMessage;

use crate::{
    reads,
    settlement::{self, token_call},
};

pub(crate) fn execute(input: &ReceiveInput, pending: &Pending) -> Response {
    let Message::AddLiquidity {
        user_holding_a,
        user_holding_b,
        user_holding_lp,
        min_amount_liquidity,
        max_amount_to_add_token_a: max_a,
        max_amount_to_add_token_b: max_b,
        ..
    } = pending.request
    else {
        unreachable!("add continuation")
    };
    let mut pool = reads::pool(pending);
    require!(
        INVALID_INPUT,
        max_a != 0 && max_b != 0 && min_amount_liquidity != 0,
        "liquidity amounts must be nonzero"
    );
    require!(
        INVALID_INPUT,
        pool.reserve_a != 0 && pool.reserve_b != 0,
        "reserves must be nonzero"
    );
    let amount_a = max_a.min(mul_div_floor(pool.reserve_a, max_b, pool.reserve_b));
    let amount_b = max_b.min(mul_div_floor(pool.reserve_b, max_a, pool.reserve_a));
    require!(
        INVALID_INPUT,
        amount_a != 0 && amount_b != 0,
        "deposit rounds to zero"
    );
    let liquidity = mul_div_floor(pool.liquidity_pool_supply, amount_a, pool.reserve_a).min(
        mul_div_floor(pool.liquidity_pool_supply, amount_b, pool.reserve_b),
    );
    require!(
        INVALID_INPUT,
        liquidity >= min_amount_liquidity,
        "liquidity below minimum"
    );
    pool.liquidity_pool_supply = pool
        .liquidity_pool_supply
        .checked_add(liquidity)
        .unwrap_or_revert(ARITHMETIC, "LP supply overflow");
    pool.reserve_a = pool
        .reserve_a
        .checked_add(amount_a)
        .unwrap_or_revert(ARITHMETIC, "reserve A overflow");
    pool.reserve_b = pool
        .reserve_b
        .checked_add(amount_b)
        .unwrap_or_revert(ARITHMETIC, "reserve B overflow");
    let deployment = &pending.pool;
    let response = Response::keep_state()
        .send(
            token_call(
                deployment,
                user_holding_a,
                &TokenMessage::Transfer {
                    to: pool.vault_a_id,
                    amount: amount_a,
                },
                None,
            )
            .with_lent_grant(input),
        )
        .send(
            token_call(
                deployment,
                user_holding_b,
                &TokenMessage::Transfer {
                    to: pool.vault_b_id,
                    amount: amount_b,
                },
                None,
            )
            .with_lent_grant(input),
        )
        .send(token_call(
            deployment,
            pool.liquidity_pool_id,
            &TokenMessage::Mint {
                definition: pool.liquidity_pool_id,
                to: user_holding_lp,
                amount: liquidity,
            },
            Some(compute_liquidity_token_pda_seed(input.receiver.account_id)),
        ))
        .event(
            Event::LiquidityAdded {
                pool: input.receiver.account_id,
                amount_a,
                amount_b,
                liquidity,
            }
            .to_program_event(),
        );
    settlement::pool(input, pool, response)
}
