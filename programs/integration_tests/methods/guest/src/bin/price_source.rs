//! A stand-in price source, as the AMM is for the TWAP oracle. Each actor forwards what a root
//! message asks, granting the given seeds, and keeps the last message another actor sent it, so
//! a test can read a reply. It can also serve a fixed price from its own versioned format.

use borsh::{BorshDeserialize, BorshSerialize};
use lee_core::{
    account::Actor,
    program::{PdaSeed, ReceiveInput, Response, SyncMessage},
};

/// The tests encode the same enum (`tests/twap_oracle.rs`).
#[derive(BorshSerialize, BorshDeserialize)]
enum SourceMessage {
    /// Send `message` (already encoded) to `to`, granting `seeds`.
    Forward {
        to: Actor,
        message: Vec<u8>,
        seeds: Vec<PdaSeed>,
    },
}

lee_core::actor_entrypoint!(raw handle_message);

fn handle_message(input: &ReceiveInput) -> Response {
    if let Some(sender) = input.from {
        // Both test formats store a version byte, ReadPrice's selector, then a quote whose
        // trailing confidence interval is u64. The standard PriceReply carries u128 instead.
        if let Some((_, compact_price)) = input
            .pre_state
            .split_first()
            .and_then(|(_, state)| state.split_first_chunk::<8>())
            .filter(|(selector, _)| selector.as_slice() == input.message)
        {
            let mut message = compact_price.to_vec();
            message.extend_from_slice(&[0; 8]);
            return Response::keep_state().send(SyncMessage {
                to: sender,
                message,
                pda_seeds: Default::default(),
                grants: Default::default(),
            });
        }
        return Response::set_state(input.message.clone());
    }
    let SourceMessage::Forward { to, message, seeds } =
        borsh::from_slice(&input.message).expect("price source message must decode");
    Response::keep_state().send(SyncMessage {
        to,
        message,
        pda_seeds: seeds.into_iter().collect(),
        // A seed grants its destination on its own: nothing to attach.
        grants: Default::default(),
    })
}
