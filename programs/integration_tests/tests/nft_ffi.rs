//! The NFT module's FFI against the real NFT guest.
//!
//! Each plan is submitted the way the wallet sends it: every mention is a declared actor,
//! the root mention receives the message, and the signing mentions sign. This is what
//! proves the plans' actors and signers are what the program accepts; `nft_ffi`'s own
//! tests only check them against the transaction table.

use integration_tests::{account, deploy, key, submit};
use lee::{error::LeeError, test_utils::TestSigner, V03State};
use lee_core::account::{AccountId, Actor};
use nft_core::Message;
use nft_ffi::{
    AccountRead, ActorStateEntry, BurnPlanRequest, CreateNftPlanRequest, DecodeAccountRequest,
    InitializeHoldingPlanRequest, NftResult, PrintPlanRequest, ProgramIdRequest,
    TransferPlanRequest, WalletAccount,
};
use serde_json::{json, Value};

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
    nft: AccountId,
}

impl Chain {
    fn new() -> Self {
        let (state, ids) = deploy(&[nft_methods::NFT_ELF]);
        let [nft] = ids[..] else {
            panic!("one program deployed")
        };
        Self { state, nft }
    }

    fn program(&self) -> String {
        hex_id(self.nft)
    }

    /// Submits `plan` as the wallet would, signing with whichever of `keys` it asks for.
    fn send(&mut self, plan: NftResult, keys: &[&TestSigner]) -> Result<(), LeeError> {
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

        assert_eq!(parse_id(&field(&plan, "programId")), self.nft);
        assert_eq!(programs, vec![self.nft; ids.len()]);
        assert_eq!(signs.len(), ids.len());

        // The harness Borsh-encodes the message; that must give back the plan's bytes.
        let message: Message = borsh::from_slice(&bytes).expect("an nft message");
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

    /// The account as `lez_core` would report it, reduced to its NFT entry.
    fn read(&self, id: AccountId) -> AccountRead {
        let account = self.state.get_account_by_id(id);
        let data = account.data.actor_state(self.nft);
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
        nft_ffi::account_status(DecodeAccountRequest {
            nft_program_id: self.program(),
            account: self.read(id),
        })
        .expect("a status")
    }

    fn decoded(&self, id: AccountId) -> Value {
        nft_ffi::decode_account(DecodeAccountRequest {
            nft_program_id: self.program(),
            account: self.read(id),
        })
        .expect("an nft account")
    }

    fn initialize(&mut self, definition: AccountId, holder: &TestSigner) {
        let program = self.program();
        self.send(
            nft_ffi::initialize_holding_plan(InitializeHoldingPlanRequest {
                nft_program_id: program,
                definition_id: hex_id(definition),
                holding_target_id: hex_id(account(holder)),
            }),
            &[holder],
        )
        .expect("initialize");
    }
}

#[test]
fn every_plan_runs_against_the_nft_guest() {
    let mut chain = Chain::new();
    let program = chain.program();
    let (art, alice, bob, carol, dave) = (key(1), key(2), key(3), key(4), key(5));
    let (art_id, alice_id, bob_id, carol_id, dave_id) = (
        account(&art),
        account(&alice),
        account(&bob),
        account(&carol),
        account(&dave),
    );

    assert_eq!(field(&chain.status(art_id), "state"), "empty");
    chain
        .send(
            nft_ffi::create_nft_plan(CreateNftPlanRequest {
                nft_program_id: program.clone(),
                definition_target_id: hex_id(art_id),
                master_target_id: hex_id(alice_id),
                name: String::from("Art"),
                printable_supply_raw: json!("3"),
                metadata_standard: String::from("Simple"),
                uri: String::from("ipfs://art"),
                creators: String::from("me"),
            }),
            &[&art, &alice],
        )
        .expect("create");
    let definition = chain.decoded(art_id);
    assert_eq!(field(&definition, "printableSupplyRaw"), "3");
    assert_eq!(
        field(&definition, "metadata"),
        json!({ "standard": "Simple", "uri": "ipfs://art", "creators": "me" })
    );
    assert_eq!(
        chain.status(alice_id),
        json!({
            "accountIdHex": hex_id(alice_id),
            "state": "master",
            "definitionIdHex": hex_id(art_id),
            "holdsNothing": false,
            "printBalanceRaw": "3",
        })
    );

    chain.initialize(art_id, &bob);
    assert_eq!(field(&chain.status(bob_id), "state"), "copy");
    assert_eq!(field(&chain.status(bob_id), "holdsNothing"), true);

    chain
        .send(
            nft_ffi::print_plan(PrintPlanRequest {
                nft_program_id: program.clone(),
                master_holding_id: hex_id(alice_id),
                recipient_holding_id: hex_id(bob_id),
            }),
            &[&alice],
        )
        .expect("print");
    assert_eq!(field(&chain.decoded(bob_id), "owned"), true);
    assert_eq!(field(&chain.status(alice_id), "printBalanceRaw"), "2");

    chain.initialize(art_id, &carol);
    chain
        .send(
            nft_ffi::transfer_plan(TransferPlanRequest {
                nft_program_id: program.clone(),
                sender_holding_id: hex_id(bob_id),
                recipient_holding_id: hex_id(carol_id),
            }),
            &[&bob],
        )
        .expect("transfer a copy");
    assert_eq!(field(&chain.status(bob_id), "holdsNothing"), true);
    assert_eq!(field(&chain.decoded(carol_id), "owned"), true);

    // The master moves whole, print rights and all.
    chain.initialize(art_id, &dave);
    chain
        .send(
            nft_ffi::transfer_plan(TransferPlanRequest {
                nft_program_id: program.clone(),
                sender_holding_id: hex_id(alice_id),
                recipient_holding_id: hex_id(dave_id),
            }),
            &[&alice],
        )
        .expect("transfer the master");
    assert_eq!(field(&chain.status(dave_id), "state"), "master");
    assert_eq!(field(&chain.status(dave_id), "printBalanceRaw"), "2");
    assert_eq!(field(&chain.status(alice_id), "holdsNothing"), true);

    chain
        .send(
            nft_ffi::burn_plan(BurnPlanRequest {
                nft_program_id: program,
                definition_id: hex_id(art_id),
                holding_id: hex_id(carol_id),
                amount_raw: json!(1),
            }),
            &[&carol],
        )
        .expect("burn a copy");
    assert_eq!(field(&chain.status(carol_id), "holdsNothing"), true);
    // Burns are the only thing that lowers the supply: 2 print rights left, no owned copy.
    assert_eq!(field(&chain.decoded(art_id), "printableSupplyRaw"), "2");
}

/// A never-used recipient is not even admitted: a declared public actor needs a signature
/// until its account exists, so the engine refuses before the NFT program runs.
#[test]
fn a_print_to_an_uninitialized_recipient_is_refused() {
    let mut chain = Chain::new();
    let program = chain.program();
    let (art, alice, carol) = (key(1), key(2), key(6));

    chain
        .send(
            nft_ffi::create_nft_plan(CreateNftPlanRequest {
                nft_program_id: program.clone(),
                definition_target_id: hex_id(account(&art)),
                master_target_id: hex_id(account(&alice)),
                name: String::from("Art"),
                printable_supply_raw: json!(2),
                metadata_standard: String::from("Expanded"),
                uri: String::new(),
                creators: String::new(),
            }),
            &[&art, &alice],
        )
        .expect("create");

    let result = chain.send(
        nft_ffi::print_plan(PrintPlanRequest {
            nft_program_id: program,
            master_holding_id: hex_id(account(&alice)),
            recipient_holding_id: hex_id(account(&carol)),
        }),
        &[&alice],
    );
    assert!(
        format!("{result:?}").contains("UnadmittedPublicActor"),
        "expected the recipient to be unadmitted, got {result:?}"
    );
    assert_eq!(
        field(&chain.status(account(&alice)), "printBalanceRaw"),
        "2"
    );
}

/// The ImageID of the binary the chain runs, in the byte order a `ProgramHeader` stores
/// it (little-endian words), as hex and as the matching base58 account id.
#[test]
fn program_id_reports_the_packaged_binary_image_id() {
    let value = nft_ffi::program_id(ProgramIdRequest {
        elf: hex::encode(nft_methods::NFT_ELF),
    })
    .expect("the packaged guest decodes");
    let expected: [u8; 32] = nft_methods::NFT_ID
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .collect::<Vec<u8>>()
        .try_into()
        .expect("eight words are 32 bytes");
    assert_eq!(field(&value, "imageId"), json!(hex::encode(expected)));
    assert_eq!(
        field(&value, "imageIdBase58"),
        json!(AccountId::new(expected).to_string())
    );
}
