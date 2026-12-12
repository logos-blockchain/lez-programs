use amm_core::{
    assert_valid_protocol_fee_bps, assert_valid_swap_fee_bps, compute_config_pda,
    compute_config_pda_seed, compute_protocol_fee_pda, compute_protocol_fee_pda_seed, event::Event,
    AmmState, Internal, Message,
};
use lee_core::program::{ReceiveInput, Response, SyncMessage};
use program_revert::{require, require_eq, require_ne, revert, INVALID_INPUT};

use crate::{actor, settlement};

pub(crate) fn forward(input: &ReceiveInput, message: Message) -> Response {
    require!(
        INVALID_INPUT,
        input.is_authorized(),
        "AMM owner or authority must authorize"
    );
    let seed = if let Message::Initialize { nonce, .. } = &message {
        Some(compute_config_pda_seed(input.receiver.account_id, *nonce))
    } else {
        None
    };
    let (to, message) = match message {
        Message::Initialize { nonce, config } => (
            compute_config_pda(
                input.receiver.program_account_id,
                input.receiver.account_id,
                nonce,
            ),
            Internal::InitializeConfig { nonce, config },
        ),
        Message::UpdateConfig {
            config,
            new_authority,
        } => (config, Internal::UpdateConfig { new_authority }),
        Message::WithdrawProtocolFees {
            config,
            token,
            destination,
            amount,
        } => (
            config,
            Internal::WithdrawProtocolFees {
                token,
                destination,
                amount,
            },
        ),
        Message::NewDefinition { .. }
        | Message::AddLiquidity { .. }
        | Message::RemoveLiquidity { .. }
        | Message::SwapExactInput { .. }
        | Message::SwapExactOutput { .. }
        | Message::SyncReserves
        | Message::CreatePriceAccounts { .. }
        | Message::ReadState => unreachable!("only admin messages are forwarded"),
    };
    Response::keep_state().send(SyncMessage::new(actor(input, to), &message).with_pda_seeds(seed))
}

pub(crate) fn internal(
    input: &ReceiveInput,
    state: Option<AmmState>,
    message: Internal,
) -> Response {
    let from = input.from.expect("internal message has a sender");
    if let Internal::InitializeConfig { nonce, config } = message {
        require!(INVALID_INPUT, state.is_none(), "AMM config already exists");
        require_eq!(
            INVALID_INPUT,
            input.receiver.account_id,
            compute_config_pda(input.receiver.program_account_id, from.account_id, nonce),
            "config does not match the owner's namespace"
        );
        assert_valid_swap_fee_bps(config.swap_fee_bps);
        assert_valid_protocol_fee_bps(config.protocol_fee_bps);
        require_ne!(
            INVALID_INPUT,
            config.token_program_id,
            input.receiver.program_account_id,
            "token program must differ from AMM"
        );
        require_ne!(
            INVALID_INPUT,
            config.twap_oracle_program_id,
            input.receiver.program_account_id,
            "oracle program must differ from AMM"
        );
        return Response::set_state(AmmState::Config(config).encode()).event(
            Event::ConfigInitialized {
                config: input.receiver.account_id,
                owner: from.account_id,
                nonce,
            }
            .to_program_event(),
        );
    }
    let Some(AmmState::Config(mut config)) = state else {
        revert!(INVALID_INPUT, "receiver is not an AMM config")
    };
    require_eq!(
        INVALID_INPUT,
        from.account_id,
        config.authority,
        "sender is not the AMM admin authority"
    );
    match message {
        Internal::UpdateConfig { new_authority } => {
            config.authority = new_authority;
            Response::set_state(AmmState::Config(config).encode()).event(
                Event::AuthorityChanged {
                    config: input.receiver.account_id,
                    authority: new_authority,
                }
                .to_program_event(),
            )
        }
        Internal::WithdrawProtocolFees {
            token,
            destination,
            amount,
        } => {
            let config_id = input.receiver.account_id;
            let source =
                compute_protocol_fee_pda(input.receiver.program_account_id, config_id, token);
            Response::keep_state()
                .send(settlement::token_call(
                    &config,
                    source,
                    &token_core::Message::Transfer {
                        to: destination,
                        amount,
                    },
                    Some(compute_protocol_fee_pda_seed(config_id, token)),
                ))
                .event(
                    Event::ProtocolFeesWithdrawn {
                        config: config_id,
                        token,
                        destination,
                        amount,
                    }
                    .to_program_event(),
                )
        }
        Internal::InitializeConfig { .. } | Internal::Execute | Internal::NewPool { .. } => {
            unreachable!("handled before admin dispatch")
        }
    }
}
