//! Constant-product AMM on LEZ's actor interface.
//!
//! Pools use authenticated state replies and lend grants only to the actors that debit
//! user funds. The token program and LEZ handle credit delivery.

pub use amm_core as core;
use amm_core::{AmmState, Internal, Message};
use lee_core::{
    account::{AccountId, Actor},
    program::{ReceiveInput, Response, StateReply},
};
use program_revert::{require_eq, UnwrapOrRevert as _, INVALID_INPUT};

mod add;
mod config;
mod new_definition;
mod reads;
mod remove;
mod settlement;
mod swap;
mod sync;
#[cfg(test)]
mod tests;

/// Dispatch one actor message, authenticating internal messages and outstanding replies.
pub fn handle_message(input: &ReceiveInput) -> Response {
    let state = AmmState::decode(&input.pre_state);
    if let Some(AmmState::Pending(pending)) = state {
        return reads::reply(input, *pending);
    }
    if let Some(AmmState::ReadingLpSupply(pending)) = state {
        return reads::lp_supply_reply(input, *pending);
    }
    if let Some(AmmState::Ready(pending)) = state {
        require_eq!(
            INVALID_INPUT,
            input.from,
            Some(input.receiver),
            "AMM continuation must be a self-message"
        );
        let message: Internal =
            borsh::from_slice(&input.message).expect("AMM continuation must decode");
        assert_eq!(message, Internal::Execute, "expected AMM continuation");
        return reads::execute(input, &pending);
    }
    if input.from_own_program() {
        let message: Internal =
            borsh::from_slice(&input.message).expect("AMM internal message must decode");
        return match message {
            Internal::Execute => panic!("no AMM continuation ready"),
            Internal::NewPool { request, terms } => {
                let Message::NewDefinition { config, .. } = *request else {
                    panic!("expected pool creation")
                };
                require_eq!(
                    INVALID_INPUT,
                    input.from,
                    Some(actor(input, config)),
                    "pool creation must come from its config"
                );
                new_definition::execute(input, state, *request, &terms)
            }
            message @ (Internal::InitializeConfig { .. }
            | Internal::UpdateConfig { .. }
            | Internal::WithdrawProtocolFees { .. }) => config::internal(input, state, message),
        };
    }
    let message: Message = borsh::from_slice(&input.message)
        .unwrap_or_revert(INVALID_INPUT, "AMM message must decode");
    match message {
        Message::ReadState => read_state(input),
        message @ Message::NewDefinition { .. } => new_definition::forward(input, state, message),
        Message::Initialize { .. }
        | Message::UpdateConfig { .. }
        | Message::WithdrawProtocolFees { .. } => config::forward(input, message),
        message @ (Message::AddLiquidity { .. }
        | Message::RemoveLiquidity { .. }
        | Message::SwapExactInput { .. }
        | Message::SwapExactOutput { .. }
        | Message::SyncReserves
        | Message::CreatePriceAccounts { .. }) => reads::start(input, state, message),
    }
}

fn actor(input: &ReceiveInput, account_id: AccountId) -> Actor {
    Actor::new(account_id, input.receiver.program_account_id)
}

fn read_state(input: &ReceiveInput) -> Response {
    let reader = input
        .from
        .unwrap_or_revert(INVALID_INPUT, "ReadState needs a sender to reply to");
    Response::keep_state().send_sync(reader, &StateReply::from(input))
}
