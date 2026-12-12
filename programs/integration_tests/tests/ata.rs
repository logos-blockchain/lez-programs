//! ATA integration tests: the real ATA, token and NFT guests, run through LEZ's public
//! execution ([`privacy`]: through its privacy-preserving circuit).
//!
//! The handler tests (in `programs/ata/src`) cover what the ATA sends; these cover what the
//! engine decides: the holding's seed authorizing it, the owner's signature authorizing the
//! ATA, and a failing credit failing the whole transaction.

#[path = "ata/privacy.rs"]
mod privacy;

use ata_core::Message;
use integration_tests::{account, assert_refused, deploy, deploy_at, key, submit};
use lee::{error::LeeError, test_utils::TestSigner, V03State};
use lee_core::{
    account::{AccountId, Actor},
    program::TransactionEvent,
};
use nft_core::{MetadataStandard, NftMetadata, NftState};
use program_revert::{INSUFFICIENT_BALANCE, INVALID_INPUT};
use token_core::TokenState;

/// Creates holdings for others.
const CREATOR: TestSigner = key(100);

struct Chain {
    state: V03State,
    token: AccountId,
    nft: AccountId,
    ata: AccountId,
}

impl Chain {
    fn new() -> Self {
        let (state, ids) = deploy(&[
            token_methods::TOKEN_ELF,
            nft_methods::NFT_ELF,
            ata_methods::ATA_ELF,
        ]);
        let [token, nft, ata] = ids[..] else {
            panic!("three programs deployed")
        };
        Self {
            state,
            token,
            nft,
            ata,
        }
    }

    /// The programs, for private calls.
    fn programs(&self) -> [(AccountId, &'static [u8]); 3] {
        [
            (self.token, token_methods::TOKEN_ELF),
            (self.nft, nft_methods::NFT_ELF),
            (self.ata, ata_methods::ATA_ELF),
        ]
    }

    /// `owner`'s ATA holding of `definition` under the asset `program`.
    fn holding(&self, program: AccountId, owner: AccountId, definition: AccountId) -> AccountId {
        ata_core::get_associated_token_account_id(
            &self.ata,
            &ata_core::compute_ata_seed(program, owner, definition),
        )
    }

    /// Sends `message` to `owner`'s ATA actor, declaring it and `declared`.
    fn ata_call(
        &mut self,
        owner: AccountId,
        declared: &[Actor],
        signers: &[&TestSigner],
        message: &Message,
    ) -> Result<Vec<TransactionEvent>, LeeError> {
        let root = Actor::new(owner, self.ata);
        let declared: Vec<Actor> = std::iter::once(root)
            .chain(declared.iter().copied())
            .collect();
        submit(&mut self.state, root, &declared, signers, message)
    }

    /// A token of `supply`, held by a fresh issuer's own holding; the definition and issuer.
    fn token_definition(&mut self, supply: u128) -> (AccountId, TestSigner) {
        let (definition, issuer) = (key(200), key(201));
        let root = Actor::new(account(&definition), self.token);
        submit(
            &mut self.state,
            root,
            &[root, Actor::new(account(&issuer), self.token)],
            &[&definition, &issuer],
            &token_core::Message::NewDefinition {
                name: "Test".to_owned(),
                total_supply: supply,
                mint_authority: None,
                holding: account(&issuer),
            },
        )
        .expect("token creation succeeds");
        (account(&definition), issuer)
    }

    /// An NFT of `printable_supply`, its master on a fresh issuer's own holding.
    fn nft_definition(&mut self, printable_supply: u128) -> (AccountId, TestSigner) {
        let (definition, issuer) = (key(202), key(203));
        let root = Actor::new(account(&definition), self.nft);
        submit(
            &mut self.state,
            root,
            &[root, Actor::new(account(&issuer), self.nft)],
            &[&definition, &issuer],
            &nft_core::Message::NewDefinition {
                name: "Art".to_owned(),
                printable_supply,
                metadata: NftMetadata {
                    standard: MetadataStandard::Simple,
                    uri: "ipfs://ata".to_owned(),
                    creators: "ata".to_owned(),
                },
                master: account(&issuer),
            },
        )
        .expect("NFT creation succeeds");
        (account(&definition), issuer)
    }

    /// Creates `owner`'s token ATA holding of `definition`. Anyone's ATA actor creates any
    /// owner's holding; the creator's runs here, admitted by its signature.
    fn create(&mut self, owner: AccountId, definition: AccountId) -> AccountId {
        let holding = self.holding(self.token, owner, definition);
        let token = self.token;
        self.ata_call(
            account(&CREATOR),
            &[Actor::new(holding, token), Actor::new(definition, token)],
            &[&CREATOR],
            &Message::Create {
                token_program_id: token,
                owner,
                definition,
            },
        )
        .expect("ATA creation succeeds");
        holding
    }

    /// Creates `owner`'s NFT ATA holding of `definition`, as [`Self::create`] does.
    fn create_nft(&mut self, owner: AccountId, definition: AccountId) -> AccountId {
        let holding = self.holding(self.nft, owner, definition);
        let nft = self.nft;
        self.ata_call(
            account(&CREATOR),
            &[Actor::new(holding, nft), Actor::new(definition, nft)],
            &[&CREATOR],
            &Message::CreateNft {
                nft_program_id: nft,
                owner,
                definition,
            },
        )
        .expect("NFT ATA creation succeeds");
        holding
    }

    /// Pays `amount` from the issuer's own holding to `to`.
    fn fund(&mut self, issuer: &TestSigner, to: AccountId, amount: u128) {
        let root = Actor::new(account(issuer), self.token);
        submit(
            &mut self.state,
            root,
            &[root, Actor::new(to, self.token)],
            &[issuer],
            &token_core::Message::Transfer { to, amount },
        )
        .expect("funding succeeds");
    }

    /// Moves the issuer's master to `to`.
    fn give_master(&mut self, issuer: &TestSigner, to: AccountId) {
        let root = Actor::new(account(issuer), self.nft);
        submit(
            &mut self.state,
            root,
            &[root, Actor::new(to, self.nft)],
            &[issuer],
            &nft_core::Message::Transfer { to },
        )
        .expect("the master moves");
    }

    /// The owner's ATA transfers `amount` of `definition` to `to`, signed by `signers`.
    fn transfer(
        &mut self,
        owner: AccountId,
        definition: AccountId,
        to: AccountId,
        amount: u128,
        signers: &[&TestSigner],
    ) -> Result<Vec<TransactionEvent>, LeeError> {
        let (token, source) = (self.token, self.holding(self.token, owner, definition));
        self.ata_call(
            owner,
            &[Actor::new(source, token), Actor::new(to, token)],
            signers,
            &Message::Transfer {
                token_program_id: token,
                definition,
                to,
                amount,
            },
        )
    }

    fn token_state(&self, id: AccountId) -> Option<TokenState> {
        TokenState::decode(
            self.state
                .get_account_by_id(id)
                .data
                .actor_state(self.token),
        )
    }

    fn balance(&self, id: AccountId) -> u128 {
        match self.token_state(id) {
            Some(TokenState::Holding(holding)) => holding.balance,
            other => panic!("expected a token holding, got {other:?}"),
        }
    }

    fn total_supply(&self, definition: AccountId) -> u128 {
        match self.token_state(definition) {
            Some(TokenState::Definition(definition)) => definition.total_supply,
            other => panic!("expected a token definition, got {other:?}"),
        }
    }

    fn nft_state(&self, id: AccountId) -> Option<NftState> {
        NftState::decode(self.state.get_account_by_id(id).data.actor_state(self.nft))
    }

    fn publications(&self) -> usize {
        self.state.publications_from(0).count()
    }
}

#[test]
fn anyone_creates_an_owners_holding_and_creating_again_keeps_its_balance() {
    let mut chain = Chain::new();
    let owner = account(&key(1));
    let (definition, issuer) = chain.token_definition(100);

    let holding = chain.create(owner, definition);
    assert_eq!(chain.balance(holding), 0);
    chain.fund(&issuer, holding, 40);
    assert_eq!(chain.create(owner, definition), holding);
    assert_eq!(chain.balance(holding), 40);

    let (art, _) = chain.nft_definition(3);
    let nft_holding = chain.create_nft(owner, art);
    assert_ne!(nft_holding, holding);
    assert!(matches!(chain.nft_state(nft_holding), Some(NftState::Copy(copy)) if !copy.owned));
}

#[test]
fn the_owner_transfers_and_burns_through_its_ata() {
    let mut chain = Chain::new();
    let (alice, bob) = (key(1), key(2));
    let (definition, issuer) = chain.token_definition(100);
    let source = chain.create(account(&alice), definition);
    let bobs_ata = chain.create(account(&bob), definition);
    chain.fund(&issuer, source, 100);

    chain
        .transfer(account(&alice), definition, bobs_ata, 30, &[&alice])
        .expect("a transfer to another ATA succeeds");
    // Any holding of the token receives, not only an ATA.
    chain
        .transfer(account(&alice), definition, account(&issuer), 20, &[&alice])
        .expect("a transfer to a plain holding succeeds");
    let token = chain.token;
    chain
        .ata_call(
            account(&alice),
            &[Actor::new(source, token), Actor::new(definition, token)],
            &[&alice],
            &Message::Burn {
                token_program_id: token,
                definition,
                amount: 10,
            },
        )
        .expect("the owner burns");

    assert_eq!(chain.balance(source), 40);
    assert_eq!(chain.balance(bobs_ata), 30);
    assert_eq!(chain.balance(account(&issuer)), 20);
    assert_eq!(chain.total_supply(definition), 90);
    // Every credit ran in its transaction: public recipients are never left waiting.
    assert_eq!(chain.publications(), 0);
}

#[test]
fn spending_needs_the_owners_signature() {
    let mut chain = Chain::new();
    let (alice, mallory) = (key(1), key(2));
    let (definition, issuer) = chain.token_definition(100);
    let source = chain.create(account(&alice), definition);
    chain.fund(&issuer, source, 100);
    // Alice's account exists once she has signed, so her ATA actor runs unsigned too.
    chain
        .transfer(account(&alice), definition, account(&issuer), 1, &[&alice])
        .expect("Alice spends");
    let before = chain.state.clone();

    let unsigned = chain.transfer(account(&alice), definition, account(&issuer), 1, &[]);
    assert_refused(
        &unsigned,
        INVALID_INPUT,
        "ATA owner must authorize spending",
    );
    // Mallory's signature authorizes Mallory's actors, not Alice's ATA.
    let wrong_signer = chain.transfer(
        account(&alice),
        definition,
        account(&issuer),
        1,
        &[&mallory],
    );
    assert_refused(
        &wrong_signer,
        INVALID_INPUT,
        "ATA owner must authorize spending",
    );
    // Mallory's own ATA reaches only Mallory's holding, which doesn't exist.
    let own_ata = chain.transfer(
        account(&mallory),
        definition,
        account(&issuer),
        1,
        &[&mallory],
    );
    assert!(own_ata.is_err());

    assert!(chain.state == before, "a refused spend changes nothing");
    assert_eq!(chain.balance(source), 99);
}

#[test]
fn a_failed_credit_rolls_back_the_debit() {
    let mut chain = Chain::new();
    let (alice, empty) = (key(1), key(2));
    let (definition, issuer) = chain.token_definition(100);
    let source = chain.create(account(&alice), definition);
    chain.fund(&issuer, source, 100);
    // An account that exists, holding only NFT state.
    let (art, _) = chain.nft_definition(1);
    let (other_token, other_issuer) = {
        let (definition, issuer) = (key(210), key(211));
        let root = Actor::new(account(&definition), chain.token);
        submit(
            &mut chain.state,
            root,
            &[root, Actor::new(account(&issuer), chain.token)],
            &[&definition, &issuer],
            &token_core::Message::NewDefinition {
                name: "Other".to_owned(),
                total_supply: 5,
                mint_authority: None,
                holding: account(&issuer),
            },
        )
        .expect("another token");
        (account(&definition), issuer)
    };
    assert_ne!(other_token, definition);
    let before = chain.state.clone();

    // The debit runs first; each credit then fails in the same transaction.
    for (to, reason) in [
        (art, "recipient has no token holding"),
        (account(&other_issuer), "recipient holds another token"),
        (definition, "recipient is a token definition"),
    ] {
        let result = chain.transfer(account(&alice), definition, to, 1, &[&alice]);
        assert_refused(&result, INVALID_INPUT, reason);
    }
    assert_refused(
        &chain.transfer(
            account(&alice),
            definition,
            account(&issuer),
            101,
            &[&alice],
        ),
        INSUFFICIENT_BALANCE,
        "insufficient balance",
    );
    // An account that doesn't exist yet isn't even admitted as a recipient.
    assert!(chain
        .transfer(account(&alice), definition, account(&empty), 1, &[&alice])
        .is_err());

    assert!(
        chain.state == before,
        "a failed credit leaves every balance as it was"
    );
    assert_eq!(chain.balance(source), 100);
    assert_eq!(chain.publications(), 0);
}

#[test]
fn nft_master_and_copy_move_and_burn_through_the_ata() {
    let mut chain = Chain::new();
    let (alice, bob, carol, dave) = (key(1), key(2), key(3), key(4));
    let (art, issuer) = chain.nft_definition(5);
    let [alices, bobs, carols, daves] =
        [&alice, &bob, &carol, &dave].map(|owner| chain.create_nft(account(owner), art));
    let nft = chain.nft;
    let root = Actor::new(account(&issuer), nft);
    submit(
        &mut chain.state,
        root,
        &[root, Actor::new(carols, nft)],
        &[&issuer],
        &nft_core::Message::PrintNft { to: carols },
    )
    .expect("the issuer prints a copy into Carol's ATA");
    chain.give_master(&issuer, alices);

    let spend = |chain: &mut Chain, owner: &TestSigner, declared: &[AccountId], message| {
        let declared: Vec<Actor> = declared.iter().map(|id| Actor::new(*id, nft)).collect();
        chain.ata_call(account(owner), &declared, &[owner], &message)
    };
    spend(
        &mut chain,
        &alice,
        &[alices, art],
        Message::BurnNft {
            nft_program_id: nft,
            definition: art,
            amount: 2,
        },
    )
    .expect("Alice burns print rights");
    spend(
        &mut chain,
        &alice,
        &[alices, bobs],
        Message::TransferNft {
            nft_program_id: nft,
            definition: art,
            to: bobs,
        },
    )
    .expect("Alice moves the master");
    spend(
        &mut chain,
        &carol,
        &[carols, daves],
        Message::TransferNft {
            nft_program_id: nft,
            definition: art,
            to: daves,
        },
    )
    .expect("Carol moves her copy");
    spend(
        &mut chain,
        &dave,
        &[daves, art],
        Message::BurnNft {
            nft_program_id: nft,
            definition: art,
            amount: 1,
        },
    )
    .expect("Dave burns the copy");

    let master =
        |state| matches!(state, Some(NftState::Master(master)) if master.print_balance == 2);
    let owned = |state| matches!(state, Some(NftState::Copy(copy)) if copy.owned);
    assert!(matches!(chain.nft_state(alices), Some(NftState::Master(m)) if m.print_balance == 0));
    assert!(master(chain.nft_state(bobs)));
    assert!(!owned(chain.nft_state(carols)));
    assert!(!owned(chain.nft_state(daves)));
    assert!(
        matches!(chain.nft_state(art), Some(NftState::Definition(d)) if d.printable_supply == 2)
    );

    let unsigned = chain.ata_call(
        account(&carol),
        &[Actor::new(carols, nft), Actor::new(daves, nft)],
        &[],
        &Message::TransferNft {
            nft_program_id: nft,
            definition: art,
            to: daves,
        },
    );
    assert_refused(
        &unsigned,
        INVALID_INPUT,
        "ATA owner must authorize spending",
    );
    assert_eq!(chain.publications(), 0);
}

#[test]
fn another_ata_deployment_derives_other_holdings() {
    let (token, ata, twin) = (
        AccountId::new([0xa0; 32]),
        AccountId::new([0xa1; 32]),
        AccountId::new([0xa2; 32]),
    );
    let mut chain = Chain {
        state: deploy_at(&[
            (token, token_methods::TOKEN_ELF),
            (AccountId::new([0xa3; 32]), nft_methods::NFT_ELF),
            (ata, ata_methods::ATA_ELF),
            (twin, ata_methods::ATA_ELF),
        ]),
        token,
        nft: AccountId::new([0xa3; 32]),
        ata,
    };
    let owner = account(&key(1));
    let (definition, _) = chain.token_definition(10);
    let first = chain.create(owner, definition);
    chain.ata = twin;
    let second = chain.create(owner, definition);
    assert_ne!(first, second);
    assert_eq!(chain.balance(first), 0);
    assert_eq!(chain.balance(second), 0);
}
