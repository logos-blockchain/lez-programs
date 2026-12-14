//! The token module's FFI against the real token guest.
//!
//! Each plan is submitted the way the wallet sends it: every mention is a declared actor,
//! the root mention receives the message, and the signing mentions sign. This is what
//! proves the plans' actors and signers are what the program accepts; `token_ffi`'s own
//! tests only check them against the transaction table.

use integration_tests::{account, deploy, key, submit};
use lee::{error::LeeError, test_utils::TestSigner, V03State};
use lee_core::account::{AccountId, Actor};
use serde_json::{json, Value};
use token_core::Message;
use token_ffi::{
    AccountRead, ActorStateEntry, BurnPlanRequest, CreateFungiblePlanRequest, DecodeAccountRequest,
    DecodeHoldingRequest, InitializeHoldingPlanRequest, MintPlanRequest,
    MintWithAuthorityPlanRequest, SetAuthorityPlanRequest, SetAuthorityWithAuthorityPlanRequest,
    TokenResult, TransferPlanRequest, WalletAccount,
};

fn hex_id(id: AccountId) -> String {
    hex::encode(id.into_value())
}

fn field(value: &Value, key: &str) -> Value {
    value
        .get(key)
        .cloned()
        .unwrap_or_else(|| panic!("{key} is missing from {value}"))
}

fn parse_id(value: &Value) -> AccountId {
    let bytes: [u8; 32] = hex::decode(value.as_str().expect("an id string"))
        .expect("hex")
        .try_into()
        .expect("32 bytes");
    AccountId::new(bytes)
}

struct Chain {
    state: V03State,
    token: AccountId,
}

impl Chain {
    fn new() -> Self {
        let (state, ids) = deploy(&[token_methods::TOKEN_ELF]);
        let [token] = ids[..] else {
            panic!("one program deployed")
        };
        Self { state, token }
    }

    fn program(&self) -> String {
        hex_id(self.token)
    }

    /// Submits `plan` as the wallet would, signing with whichever of `keys` it asks for.
    fn send(&mut self, plan: TokenResult, keys: &[&TestSigner]) -> Result<(), LeeError> {
        let plan = plan.expect("the plan builds");
        let ids: Vec<AccountId> = field(&plan, "accountIds")
            .as_array()
            .expect("accountIds")
            .iter()
            .map(parse_id)
            .collect();
        let programs: Vec<AccountId> = field(&plan, "actorPrograms")
            .as_array()
            .expect("actorPrograms")
            .iter()
            .map(parse_id)
            .collect();
        let signs: Vec<bool> =
            serde_json::from_value(field(&plan, "signingRequirements")).expect("signers");
        let root = usize::try_from(field(&plan, "rootMention").as_u64().expect("rootMention"))
            .expect("an index");
        let bytes: Vec<u8> = serde_json::from_value(field(&plan, "message")).expect("message");

        assert_eq!(parse_id(&field(&plan, "programId")), self.token);
        assert_eq!(programs, vec![self.token; ids.len()]);
        assert_eq!(signs.len(), ids.len());

        // The harness Borsh-encodes the message; that must give back the plan's bytes.
        let message: Message = borsh::from_slice(&bytes).expect("a token message");
        assert_eq!(borsh::to_vec(&message).expect("encodes"), bytes);

        let signers: Vec<&TestSigner> = ids
            .iter()
            .zip(&signs)
            .filter(|(_, signs)| **signs)
            .map(|(id, _)| {
                *keys
                    .iter()
                    .find(|key| account(key) == *id)
                    .expect("a key for every signing mention")
            })
            .collect();
        let declared: Vec<Actor> = ids
            .iter()
            .zip(&programs)
            .map(|(id, program)| Actor::new(*id, *program))
            .collect();
        let root = *declared.get(root).expect("the root is a mention");
        submit(&mut self.state, root, &declared, &signers, &message).map(|_| ())
    }

    /// The account as `lez_core` would report it, reduced to its token entry.
    fn read(&self, id: AccountId) -> AccountRead {
        let account = self.state.get_account_by_id(id);
        let data = account.data.actor_state(self.token);
        AccountRead {
            id: hex_id(id),
            status: String::from("ok"),
            account: Some(WalletAccount {
                nonce: account.nonce.0.to_string(),
                actor_states: if data.is_empty() {
                    vec![]
                } else {
                    vec![ActorStateEntry {
                        program: self.program(),
                        data: hex::encode(data),
                    }]
                },
            }),
        }
    }

    fn status(&self, id: AccountId) -> Value {
        token_ffi::account_status(DecodeAccountRequest {
            token_program_id: self.program(),
            account: self.read(id),
        })
        .expect("a status")
    }

    fn definition(&self, id: AccountId) -> Value {
        token_ffi::decode_account(DecodeAccountRequest {
            token_program_id: self.program(),
            account: self.read(id),
        })
        .expect("a definition")
    }

    fn balance(&self, id: AccountId) -> String {
        let holding = token_ffi::decode_holding(DecodeHoldingRequest {
            token_program_id: self.program(),
            holding: self.read(id),
        })
        .expect("a holding");
        field(&holding, "balanceRaw")
            .as_str()
            .expect("a balance")
            .to_owned()
    }
}

#[test]
fn every_plan_runs_against_the_token_guest() {
    let mut chain = Chain::new();
    let program = chain.program();
    let (definition, alice, bob, minter) = (key(1), key(2), key(3), key(4));
    let (definition_id, alice_id, bob_id, minter_id) = (
        account(&definition),
        account(&alice),
        account(&bob),
        account(&minter),
    );

    assert_eq!(field(&chain.status(definition_id), "state"), "empty");
    chain
        .send(
            token_ffi::create_fungible_plan(CreateFungiblePlanRequest {
                token_program_id: program.clone(),
                definition_target_id: hex_id(definition_id),
                holding_target_id: hex_id(alice_id),
                name: String::from("Pebble"),
                total_supply_raw: json!("1000"),
                mint_authority: String::from("self"),
            }),
            &[&definition, &alice],
        )
        .expect("create");
    assert_eq!(field(&chain.status(definition_id), "state"), "definition");
    assert_eq!(
        field(&chain.definition(definition_id), "totalSupplyRaw"),
        "1000"
    );
    assert_eq!(
        field(&chain.definition(definition_id), "mintAuthorityIdHex"),
        hex_id(definition_id)
    );
    assert_eq!(chain.balance(alice_id), "1000");

    assert_eq!(field(&chain.status(bob_id), "state"), "empty");
    chain
        .send(
            token_ffi::initialize_holding_plan(InitializeHoldingPlanRequest {
                token_program_id: program.clone(),
                definition_id: hex_id(definition_id),
                holding_target_id: hex_id(bob_id),
            }),
            &[&bob],
        )
        .expect("initialize");
    assert_eq!(
        chain.status(bob_id),
        json!({
            "accountIdHex": hex_id(bob_id),
            "state": "holding",
            "definitionIdHex": hex_id(definition_id),
        })
    );

    chain
        .send(
            token_ffi::transfer_plan(TransferPlanRequest {
                token_program_id: program.clone(),
                sender_holding_id: hex_id(alice_id),
                recipient_holding_id: hex_id(bob_id),
                amount_raw: json!("300"),
            }),
            &[&alice],
        )
        .expect("transfer");
    assert_eq!(chain.balance(alice_id), "700");
    assert_eq!(chain.balance(bob_id), "300");

    chain
        .send(
            token_ffi::burn_plan(BurnPlanRequest {
                token_program_id: program.clone(),
                definition_id: hex_id(definition_id),
                holding_id: hex_id(alice_id),
                amount_raw: json!("100"),
            }),
            &[&alice],
        )
        .expect("burn");
    assert_eq!(chain.balance(alice_id), "600");
    assert_eq!(
        field(&chain.definition(definition_id), "totalSupplyRaw"),
        "900"
    );

    chain
        .send(
            token_ffi::mint_plan(MintPlanRequest {
                token_program_id: program.clone(),
                definition_id: hex_id(definition_id),
                holding_id: hex_id(bob_id),
                amount_raw: json!("50"),
            }),
            &[&definition],
        )
        .expect("self-authority mint");
    assert_eq!(chain.balance(bob_id), "350");

    chain
        .send(
            token_ffi::set_authority_plan(SetAuthorityPlanRequest {
                token_program_id: program.clone(),
                definition_id: hex_id(definition_id),
                new_authority: hex_id(minter_id),
            }),
            &[&definition],
        )
        .expect("hand the authority to the minter");
    assert_eq!(
        field(&chain.definition(definition_id), "mintAuthorityIdHex"),
        hex_id(minter_id)
    );

    chain
        .send(
            token_ffi::mint_with_authority_plan(MintWithAuthorityPlanRequest {
                token_program_id: program.clone(),
                definition_id: hex_id(definition_id),
                holding_id: hex_id(alice_id),
                authority_id: hex_id(minter_id),
                amount_raw: json!("25"),
            }),
            &[&minter],
        )
        .expect("external-authority mint");
    assert_eq!(chain.balance(alice_id), "625");
    assert_eq!(
        field(&chain.definition(definition_id), "totalSupplyRaw"),
        "975"
    );

    chain
        .send(
            token_ffi::set_authority_with_authority_plan(SetAuthorityWithAuthorityPlanRequest {
                token_program_id: program.clone(),
                definition_id: hex_id(definition_id),
                authority_id: hex_id(minter_id),
                new_authority: String::from("self"),
            }),
            &[&minter],
        )
        .expect("the minter hands the authority back");
    assert_eq!(
        field(&chain.definition(definition_id), "mintAuthorityIdHex"),
        hex_id(definition_id)
    );

    chain
        .send(
            token_ffi::set_authority_plan(SetAuthorityPlanRequest {
                token_program_id: program,
                definition_id: hex_id(definition_id),
                new_authority: String::from("none"),
            }),
            &[&definition],
        )
        .expect("renounce");
    assert!(field(&chain.definition(definition_id), "mintAuthorityIdHex").is_null());
}

/// An external authority that holds the token mints into its own holding: the plan names
/// that account once, signing.
#[test]
fn an_external_authority_mints_into_its_own_holding() {
    let mut chain = Chain::new();
    let program = chain.program();
    let (definition, alice, bob) = (key(1), key(2), key(3));
    let (definition_id, alice_id, bob_id) = (account(&definition), account(&alice), account(&bob));

    chain
        .send(
            token_ffi::create_fungible_plan(CreateFungiblePlanRequest {
                token_program_id: program.clone(),
                definition_target_id: hex_id(definition_id),
                holding_target_id: hex_id(alice_id),
                name: String::from("Pebble"),
                total_supply_raw: json!("10"),
                mint_authority: String::from("self"),
            }),
            &[&definition, &alice],
        )
        .expect("create");
    chain
        .send(
            token_ffi::initialize_holding_plan(InitializeHoldingPlanRequest {
                token_program_id: program.clone(),
                definition_id: hex_id(definition_id),
                holding_target_id: hex_id(bob_id),
            }),
            &[&bob],
        )
        .expect("initialize");
    chain
        .send(
            token_ffi::set_authority_plan(SetAuthorityPlanRequest {
                token_program_id: program.clone(),
                definition_id: hex_id(definition_id),
                new_authority: hex_id(bob_id),
            }),
            &[&definition],
        )
        .expect("hand the authority to bob's holding");

    chain
        .send(
            token_ffi::mint_with_authority_plan(MintWithAuthorityPlanRequest {
                token_program_id: program,
                definition_id: hex_id(definition_id),
                holding_id: hex_id(bob_id),
                authority_id: hex_id(bob_id),
                amount_raw: json!("7"),
            }),
            &[&bob],
        )
        .expect("bob mints into his own holding");
    assert_eq!(chain.balance(bob_id), "7");
    assert_eq!(
        field(&chain.definition(definition_id), "totalSupplyRaw"),
        "17"
    );
    assert_eq!(field(&chain.status(bob_id), "state"), "holding");
}

/// A never-used recipient is not even admitted: a declared public actor needs a signature
/// until its account exists, so the engine refuses before the token program runs. (Signed,
/// the program refuses it too: `token.rs`.)
#[test]
fn a_transfer_to_an_uninitialized_recipient_is_refused() {
    let mut chain = Chain::new();
    let program = chain.program();
    let (definition, alice, carol) = (key(1), key(2), key(5));

    chain
        .send(
            token_ffi::create_fungible_plan(CreateFungiblePlanRequest {
                token_program_id: program.clone(),
                definition_target_id: hex_id(account(&definition)),
                holding_target_id: hex_id(account(&alice)),
                name: String::from("Pebble"),
                total_supply_raw: json!(10),
                mint_authority: String::from("none"),
            }),
            &[&definition, &alice],
        )
        .expect("create");

    let result = chain.send(
        token_ffi::transfer_plan(TransferPlanRequest {
            token_program_id: program,
            sender_holding_id: hex_id(account(&alice)),
            recipient_holding_id: hex_id(account(&carol)),
            amount_raw: json!(1),
        }),
        &[&alice],
    );
    assert!(
        format!("{result:?}").contains("UnadmittedPublicActor"),
        "expected the recipient to be unadmitted, got {result:?}"
    );
    assert_eq!(chain.balance(account(&alice)), "10");
}
