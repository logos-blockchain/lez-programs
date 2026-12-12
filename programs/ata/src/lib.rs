//! ATA: deterministic token and NFT holdings per (asset program, owner, definition).
//!
//! Each holding is a public PDA of this program, so only this program can authorize it, by
//! its seed. The owner's ATA actor decides when it does: creation is open to anyone,
//! spending needs the owner's authorization. Balances, supply, events and delivery stay
//! with the asset programs.

pub use ata_core as core;
use ata_core::Message;
use borsh::BorshSerialize;
use lee_core::{
    account::{AccountId, Actor},
    program::{ReceiveInput, Response, SyncMessage},
};
use program_revert::{require, UnwrapOrRevert as _, INVALID_INPUT};

#[cfg(test)]
mod tests;

pub fn handle_message(input: &ReceiveInput) -> Response {
    let message: Message = borsh::from_slice(&input.message)
        .unwrap_or_revert(INVALID_INPUT, "ATA message must decode");
    // Spending acts on the receiver's own holding: the owner is whoever's ATA actor this is.
    let owner = input.receiver.account_id;
    let call = match message {
        Message::Create {
            token_program_id,
            owner,
            definition,
        } => holding_call(
            input,
            owner,
            token_program_id,
            definition,
            &token_core::Message::InitializeHolding { definition },
        ),
        Message::CreateNft {
            nft_program_id,
            owner,
            definition,
        } => holding_call(
            input,
            owner,
            nft_program_id,
            definition,
            &nft_core::Message::InitializeHolding { definition },
        ),
        Message::Transfer {
            token_program_id,
            definition,
            to,
            amount,
        } => {
            authorize(input);
            holding_call(
                input,
                owner,
                token_program_id,
                definition,
                &token_core::Message::Transfer { to, amount },
            )
        }
        Message::Burn {
            token_program_id,
            definition,
            amount,
        } => {
            authorize(input);
            holding_call(
                input,
                owner,
                token_program_id,
                definition,
                &token_core::Message::Burn { amount },
            )
        }
        Message::TransferNft {
            nft_program_id,
            definition,
            to,
        } => {
            authorize(input);
            holding_call(
                input,
                owner,
                nft_program_id,
                definition,
                &nft_core::Message::Transfer { to },
            )
        }
        Message::BurnNft {
            nft_program_id,
            definition,
            amount,
        } => {
            authorize(input);
            holding_call(
                input,
                owner,
                nft_program_id,
                definition,
                &nft_core::Message::Burn { amount },
            )
        }
    };
    Response::keep_state().send(call)
}

/// The owner's signature or private authorization, or a grant lent by a program acting for it.
fn authorize(input: &ReceiveInput) {
    require!(
        INVALID_INPUT,
        input.is_authorized(),
        "ATA owner must authorize spending"
    );
}

/// `message` to `owner`'s derived holding under `program`, authorized by the holding's seed.
fn holding_call(
    input: &ReceiveInput,
    owner: AccountId,
    program: AccountId,
    definition: AccountId,
    message: &impl BorshSerialize,
) -> SyncMessage {
    let seed = ata_core::compute_ata_seed(program, owner, definition);
    let holding =
        ata_core::get_associated_token_account_id(&input.receiver.program_account_id, &seed);
    SyncMessage::new(Actor::new(holding, program), message).with_pda_seeds([seed])
}
