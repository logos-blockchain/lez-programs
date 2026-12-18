use amm_core::{
    compute_protocol_fee_pda, compute_vault_pda_seed, event::Event, protocol_fee_amount,
    swap_exact_in_amounts, swap_exact_out_amounts, Message, Pending,
};
use lee_core::program::{ReceiveInput, Response};
use program_revert::{require, require_eq, UnwrapOrRevert as _, ARITHMETIC, INVALID_INPUT};
use token_core::Message as TokenMessage;

use crate::{
    reads,
    settlement::{self, token_call},
};

pub(crate) fn execute(input: &ReceiveInput, pending: &Pending) -> Response {
    let mut pool = reads::pool(pending);
    let (Message::SwapExactInput { token_in, .. } | Message::SwapExactOutput { token_in, .. }) =
        pending.request
    else {
        unreachable!("expected swap");
    };
    let a_to_b = if token_in == pool.definition_token_a_id {
        true
    } else {
        require_eq!(
            INVALID_INPUT,
            token_in,
            pool.definition_token_b_id,
            "input token is not part of the pool"
        );
        false
    };
    let (reserve_in, reserve_out, vault_in, vault_out, token_out) = if a_to_b {
        (
            pool.reserve_a,
            pool.reserve_b,
            pool.vault_a_id,
            pool.vault_b_id,
            pool.definition_token_b_id,
        )
    } else {
        (
            pool.reserve_b,
            pool.reserve_a,
            pool.vault_b_id,
            pool.vault_a_id,
            pool.definition_token_a_id,
        )
    };
    require!(
        INVALID_INPUT,
        reserve_in != 0 && reserve_out != 0,
        "reserves must be nonzero"
    );
    let deployment = &pending.pool;
    let (from, to, amount_in, amount_out, effective) = match pending.request {
        Message::SwapExactInput {
            user_input_holding,
            user_output_holding,
            swap_amount_in,
            min_amount_out,
            ..
        } => {
            let (effective, out) =
                swap_exact_in_amounts(swap_amount_in, reserve_in, reserve_out, pool.swap_fee_bps);
            require!(INVALID_INPUT, out >= min_amount_out, "output below minimum");
            (
                user_input_holding,
                user_output_holding,
                swap_amount_in,
                out,
                effective,
            )
        }
        Message::SwapExactOutput {
            user_input_holding,
            user_output_holding,
            exact_amount_out,
            max_amount_in,
            ..
        } => {
            let (effective, amount_in) = swap_exact_out_amounts(
                exact_amount_out,
                reserve_in,
                reserve_out,
                pool.swap_fee_bps,
            )
            .unwrap_or_revert(INVALID_INPUT, "unfulfillable exact output");
            require!(
                INVALID_INPUT,
                amount_in <= max_amount_in,
                "input exceeds maximum"
            );
            (
                user_input_holding,
                user_output_holding,
                amount_in,
                exact_amount_out,
                effective,
            )
        }
        Message::Initialize { .. }
        | Message::UpdateConfig { .. }
        | Message::NewDefinition { .. }
        | Message::AddLiquidity { .. }
        | Message::RemoveLiquidity { .. }
        | Message::SyncReserves
        | Message::CreatePriceAccounts { .. }
        | Message::WithdrawProtocolFees { .. }
        | Message::ReadState => unreachable!("swap continuation"),
    };
    require!(
        INVALID_INPUT,
        effective != 0 && amount_out != 0,
        "swap amounts must be nonzero"
    );
    let swap_fee = amount_in
        .checked_sub(effective)
        .expect("effective input is at most gross input");
    let protocol_fee = protocol_fee_amount(swap_fee, pool.protocol_fee_bps);
    let net = amount_in
        .checked_sub(protocol_fee)
        .expect("protocol fee is part of input");
    let new_in = reserve_in
        .checked_add(net)
        .unwrap_or_revert(ARITHMETIC, "input reserve overflow");
    let new_out = reserve_out
        .checked_sub(amount_out)
        .expect("output reserve underflow");
    (pool.reserve_a, pool.reserve_b) = if a_to_b {
        (new_in, new_out)
    } else {
        (new_out, new_in)
    };
    let mut response = Response::keep_state()
        .send(
            token_call(
                deployment,
                from,
                &TokenMessage::Transfer {
                    to: vault_in,
                    amount: amount_in,
                },
                None,
            )
            .with_lent_grant(input),
        )
        .send(token_call(
            deployment,
            vault_out,
            &TokenMessage::Transfer {
                to,
                amount: amount_out,
            },
            Some(compute_vault_pda_seed(input.receiver.account_id, token_out)),
        ));
    if protocol_fee != 0 {
        let fee_holding =
            compute_protocol_fee_pda(input.receiver.program_account_id, pool.config_id, token_in);
        response = response.send(token_call(
            deployment,
            vault_in,
            &TokenMessage::Transfer {
                to: fee_holding,
                amount: protocol_fee,
            },
            Some(compute_vault_pda_seed(input.receiver.account_id, token_in)),
        ));
    }
    response = response.event(
        Event::Swapped {
            pool: input.receiver.account_id,
            token_in,
            amount_in,
            amount_out,
            protocol_fee,
        }
        .to_program_event(),
    );
    settlement::pool(input, pool, response)
}
