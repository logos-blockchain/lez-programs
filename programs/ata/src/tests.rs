use ata_core::Message;
use lee_core::{
    account::{AccountId, Actor},
    program::{ReceiveInput, Response, SyncMessage},
};

use crate::handle_message;

const ATA: AccountId = AccountId::new([1; 32]);
const ASSET: AccountId = AccountId::new([2; 32]);
const OWNER: AccountId = AccountId::new([3; 32]);
const DEF: AccountId = AccountId::new([4; 32]);
const TO: AccountId = AccountId::new([5; 32]);
const STRANGER: AccountId = AccountId::new([6; 32]);

/// Runs `message` at `account`'s ATA actor; `authorized` grants the delivery that actor.
fn run(account: AccountId, authorized: bool, message: &Message) -> Response {
    let receiver = Actor::new(account, ATA);
    handle_message(&ReceiveInput {
        receiver,
        from: None,
        grants: if authorized {
            [receiver].into()
        } else {
            Default::default()
        },
        pre_state: Vec::new().into(),
        message: borsh::to_vec(message).unwrap(),
    })
}

/// `message` to `owner`'s derived holding under `ASSET`, authorized by its seed.
fn to_holding(owner: AccountId, message: &impl borsh::BorshSerialize) -> Response {
    let seed = ata_core::compute_ata_seed(ASSET, owner, DEF);
    let holding = ata_core::get_associated_token_account_id(&ATA, &seed);
    Response::keep_state()
        .send(SyncMessage::new(Actor::new(holding, ASSET), message).with_pda_seeds([seed]))
}

fn spending() -> [Message; 4] {
    [
        Message::Transfer {
            token_program_id: ASSET,
            definition: DEF,
            to: TO,
            amount: 7,
        },
        Message::Burn {
            token_program_id: ASSET,
            definition: DEF,
            amount: 7,
        },
        Message::TransferNft {
            nft_program_id: ASSET,
            definition: DEF,
            to: TO,
        },
        Message::BurnNft {
            nft_program_id: ASSET,
            definition: DEF,
            amount: 1,
        },
    ]
}

#[test]
fn anyone_creates_anyones_holding_by_its_seed() {
    let token = Message::Create {
        token_program_id: ASSET,
        owner: OWNER,
        definition: DEF,
    };
    assert_eq!(
        run(STRANGER, false, &token),
        to_holding(
            OWNER,
            &token_core::Message::InitializeHolding { definition: DEF }
        )
    );
    let nft = Message::CreateNft {
        nft_program_id: ASSET,
        owner: OWNER,
        definition: DEF,
    };
    assert_eq!(
        run(STRANGER, false, &nft),
        to_holding(
            OWNER,
            &nft_core::Message::InitializeHolding { definition: DEF }
        )
    );
}

#[test]
fn the_owner_spends_from_its_own_holding_by_its_seed() {
    let [transfer, burn, transfer_nft, burn_nft] = spending();
    assert_eq!(
        run(OWNER, true, &transfer),
        to_holding(OWNER, &token_core::Message::Transfer { to: TO, amount: 7 })
    );
    assert_eq!(
        run(OWNER, true, &burn),
        to_holding(OWNER, &token_core::Message::Burn { amount: 7 })
    );
    assert_eq!(
        run(OWNER, true, &transfer_nft),
        to_holding(OWNER, &nft_core::Message::Transfer { to: TO })
    );
    assert_eq!(
        run(OWNER, true, &burn_nft),
        to_holding(OWNER, &nft_core::Message::Burn { amount: 1 })
    );
}

#[test]
fn spending_needs_the_owners_authorization() {
    for message in spending() {
        let refused = std::panic::catch_unwind(|| run(OWNER, false, &message));
        let reason = refused.expect_err("unauthorized spending is refused");
        assert_eq!(
            reason.downcast_ref::<&str>(),
            Some(&"ATA owner must authorize spending"),
            "{message:?}"
        );
    }
}

#[test]
fn a_grant_over_another_actor_does_not_authorize_spending() {
    let [transfer, ..] = spending();
    let receiver = Actor::new(OWNER, ATA);
    let input = ReceiveInput {
        receiver,
        from: Some(Actor::new(STRANGER, ASSET)),
        grants: [Actor::new(OWNER, ASSET), Actor::new(STRANGER, ATA)].into(),
        pre_state: Vec::new().into(),
        message: borsh::to_vec(&transfer).unwrap(),
    };
    assert!(std::panic::catch_unwind(|| handle_message(&input)).is_err());
}

#[test]
fn holdings_are_distinct_per_program_owner_definition_and_deployment() {
    let base = ata_core::compute_ata_seed(ASSET, OWNER, DEF);
    for other in [
        ata_core::compute_ata_seed(TO, OWNER, DEF),
        ata_core::compute_ata_seed(ASSET, TO, DEF),
        ata_core::compute_ata_seed(ASSET, OWNER, TO),
    ] {
        assert_ne!(base, other);
    }
    assert_ne!(
        ata_core::get_associated_token_account_id(&ATA, &base),
        ata_core::get_associated_token_account_id(&STRANGER, &base)
    );
}
