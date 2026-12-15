use lee_core::account::AccountId;
use nft_core::{
    Message, MetadataStandard, NftCopy, NftDefinition, NftMaster, NftMetadata, NftState,
    MAX_CREATORS_LEN, MAX_NAME_LEN, MAX_URI_LEN,
};
use serde_json::{json, Value};

use super::{
    account_status, burn_plan, create_nft_plan, decode_account, decode_definition, decode_holding,
    initialize_holding_plan, print_plan, program_id, transfer_plan, BurnPlanRequest,
    CreateNftPlanRequest, DecodeAccountRequest, DecodeDefinitionRequest, DecodeHoldingRequest,
    InitializeHoldingPlanRequest, NftResult, PrintPlanRequest, ProgramIdRequest,
    TransferPlanRequest,
};
use crate::account::{account_id_hex, account_read, AccountRead, ActorStateEntry, WalletAccount};

// Hex letters in both, so an uppercase spelling differs.
const NFT_PROGRAM_ID: AccountId = AccountId::new([0xab_u8; 32]);
const OTHER_PROGRAM_ID: AccountId = AccountId::new([0xcd_u8; 32]);

fn id(seed: u8) -> AccountId {
    AccountId::new([seed; 32])
}

fn id_hex(seed: u8) -> String {
    account_id_hex(id(seed))
}

fn program() -> String {
    account_id_hex(NFT_PROGRAM_ID)
}

fn ok<T, E: core::fmt::Display>(result: Result<T, E>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{error}"),
    }
}

fn assert_error(result: NftResult, expected: &str) {
    match result {
        Ok(value) => panic!("expected {expected}, got {value}"),
        Err(error) => assert_eq!(error.code(), expected),
    }
}

/// A read of `seed`'s account holding `state` under the NFT program.
fn nft_read(seed: u8, state: &NftState) -> AccountRead {
    account_read(id(seed), &[(NFT_PROGRAM_ID, &state.encode())])
}

fn metadata(standard: MetadataStandard) -> NftMetadata {
    NftMetadata {
        standard,
        uri: String::from("ipfs://art"),
        creators: String::from("me"),
    }
}

fn definition_state(name: &str, printable_supply: u128) -> NftState {
    NftState::Definition(NftDefinition {
        name: name.to_owned(),
        printable_supply,
        metadata: metadata(MetadataStandard::Expanded),
    })
}

fn master_state(definition: AccountId, print_balance: u128) -> NftState {
    NftState::Master(NftMaster {
        definition_id: definition,
        print_balance,
    })
}

fn copy_state(definition: AccountId, owned: bool) -> NftState {
    NftState::Copy(NftCopy {
        definition_id: definition,
        owned,
    })
}

fn decode_account_of(read: AccountRead) -> NftResult {
    decode_account(DecodeAccountRequest {
        nft_program_id: program(),
        account: read,
    })
}

fn status_of(read: AccountRead) -> NftResult {
    account_status(DecodeAccountRequest {
        nft_program_id: program(),
        account: read,
    })
}

fn create_request(definition: u8, master: u8) -> CreateNftPlanRequest {
    CreateNftPlanRequest {
        nft_program_id: program(),
        definition_target_id: id_hex(definition),
        master_target_id: id_hex(master),
        name: String::from("Art"),
        printable_supply_raw: json!(3),
        metadata_standard: String::from("Simple"),
        uri: String::from("ipfs://art"),
        creators: String::from("me"),
    }
}

fn burn_request(amount_raw: Value) -> BurnPlanRequest {
    BurnPlanRequest {
        nft_program_id: program(),
        definition_id: id_hex(70),
        holding_id: id_hex(71),
        amount_raw,
    }
}

/// Checks a plan's transaction shape and returns its decoded message.
fn assert_plan<const N: usize>(
    plan: &Value,
    expected_account_ids: [String; N],
    expected_signers: [bool; N],
) -> Message {
    assert_eq!(plan["programId"], program());
    assert_eq!(plan["accountIds"], json!(Vec::from(expected_account_ids)));
    assert_eq!(plan["rootMention"], 0);
    assert_eq!(
        plan["signingRequirements"],
        json!(Vec::from(expected_signers))
    );
    assert_eq!(plan["actorPrograms"], json!(vec![program(); N]));
    let bytes: Vec<u8> = ok(serde_json::from_value(plan["message"].clone()));
    ok(borsh::from_slice::<Message>(&bytes))
}

#[test]
fn definition_decode_reports_supply_and_metadata() {
    let definition = ok(decode_definition(DecodeDefinitionRequest {
        nft_program_id: program(),
        definition: nft_read(1, &definition_state("Art", u128::MAX)),
    }));
    assert_eq!(definition["accountType"], "definition");
    assert_eq!(definition["kind"], "nft");
    assert_eq!(definition["accountIdHex"], id_hex(1));
    assert_eq!(definition["accountId"], id(1).to_string());
    assert_eq!(definition["name"], "Art");
    assert_eq!(definition["printableSupplyRaw"], u128::MAX.to_string());
    assert_eq!(
        definition["metadata"],
        json!({ "standard": "Expanded", "uri": "ipfs://art", "creators": "me" })
    );
}

#[test]
fn holding_decode_reports_masters_and_copies() {
    let definition = id(9);
    let master = ok(decode_holding(DecodeHoldingRequest {
        nft_program_id: program(),
        holding: nft_read(5, &master_state(definition, u128::MAX)),
    }));
    assert_eq!(master["accountType"], "holding");
    assert_eq!(master["kind"], "master");
    assert_eq!(master["accountIdHex"], id_hex(5));
    assert_eq!(master["definitionId"], definition.to_string());
    assert_eq!(master["definitionIdHex"], account_id_hex(definition));
    assert_eq!(master["printBalanceRaw"], u128::MAX.to_string());
    assert_eq!(master["holdsNothing"], false);

    let spent = ok(decode_holding(DecodeHoldingRequest {
        nft_program_id: program(),
        holding: nft_read(6, &master_state(definition, 0)),
    }));
    assert_eq!(spent["holdsNothing"], true);

    let copy = ok(decode_holding(DecodeHoldingRequest {
        nft_program_id: program(),
        holding: nft_read(7, &copy_state(definition, true)),
    }));
    assert_eq!(copy["kind"], "copy");
    assert_eq!(copy["definitionIdHex"], account_id_hex(definition));
    assert_eq!(copy["owned"], true);
    assert_eq!(copy["holdsNothing"], false);

    let empty = ok(decode_holding(DecodeHoldingRequest {
        nft_program_id: program(),
        holding: nft_read(8, &copy_state(definition, false)),
    }));
    assert_eq!(empty["owned"], false);
    assert_eq!(empty["holdsNothing"], true);
}

#[test]
fn decode_rejects_malformed_truncated_trailing_and_wrong_variant_state() {
    let valid = definition_state("Exact", 17).encode();
    let mut truncated = valid.clone();
    assert!(truncated.pop().is_some());
    let mut trailing = valid;
    trailing.push(0);

    for bytes in [truncated, trailing, vec![u8::MAX], vec![0]] {
        assert_error(
            decode_definition(DecodeDefinitionRequest {
                nft_program_id: program(),
                definition: account_read(id(13), &[(NFT_PROGRAM_ID, &bytes)]),
            }),
            "invalid_account_data",
        );
    }

    assert_error(
        decode_definition(DecodeDefinitionRequest {
            nft_program_id: program(),
            definition: nft_read(14, &master_state(id(15), 1)),
        }),
        "invalid_definition_data",
    );
    assert_error(
        decode_holding(DecodeHoldingRequest {
            nft_program_id: program(),
            holding: nft_read(16, &definition_state("Def", 1)),
        }),
        "invalid_holding_data",
    );
}

#[test]
fn discovery_decodes_any_state_and_refuses_accounts_without_one() {
    let kinds = [
        (nft_read(19, &definition_state("D", 1)), "nft"),
        (nft_read(20, &master_state(id(18), 1)), "master"),
        (nft_read(21, &copy_state(id(18), true)), "copy"),
    ];
    for (read, kind) in kinds {
        assert_eq!(ok(decode_account_of(read))["kind"], kind);
    }

    assert_error(
        decode_account_of(account_read(id(22), &[])),
        "nft_program_mismatch",
    );
    assert_error(
        decode_account_of(account_read(id(23), &[(NFT_PROGRAM_ID, &[])])),
        "nft_program_mismatch",
    );
}

#[test]
fn decode_picks_the_nft_entry_among_other_programs_states() {
    let state = copy_state(id(30), true).encode();
    let read = account_read(
        id(31),
        &[(OTHER_PROGRAM_ID, &[1, 2, 3]), (NFT_PROGRAM_ID, &state)],
    );
    assert_eq!(ok(decode_account_of(read))["kind"], "copy");

    // Only another program's state: not an NFT account, whatever its bytes are.
    assert_error(
        decode_account_of(account_read(id(32), &[(OTHER_PROGRAM_ID, &state)])),
        "nft_program_mismatch",
    );
}

#[test]
fn decode_rejects_failed_reads_bad_identifiers_and_malformed_reads() {
    assert_error(
        decode_holding(DecodeHoldingRequest {
            nft_program_id: program(),
            holding: AccountRead {
                id: id_hex(23),
                status: String::from("read_failed"),
                account: None,
            },
        }),
        "account_read_failed",
    );
    assert_error(
        decode_holding(DecodeHoldingRequest {
            nft_program_id: String::from("not-a-program-id"),
            holding: nft_read(24, &copy_state(id(25), true)),
        }),
        "bad_request",
    );

    let entry = |program: &str, data: &str| ActorStateEntry {
        program: program.to_owned(),
        data: data.to_owned(),
    };
    let read = |nonce: &str, actor_states: Vec<ActorStateEntry>| AccountRead {
        id: id_hex(26),
        status: String::from("ok"),
        account: Some(WalletAccount {
            nonce: nonce.to_owned(),
            actor_states,
        }),
    };
    let program = program();
    for malformed in [
        AccountRead {
            id: id_hex(26),
            status: String::from("ok"),
            account: None,
        },
        AccountRead {
            id: String::from("not-an-id"),
            ..read("0", vec![])
        },
        read("-1", vec![]),
        read("0", vec![entry(&program.to_uppercase(), "")]),
        read("0", vec![entry(&program, "abc")]),
        read("0", vec![entry(&program, "00"), entry(&program, "00")]),
    ] {
        assert_error(decode_account_of(malformed), "bad_request");
    }
}

#[test]
fn account_status_reports_every_state() {
    let empty = ok(status_of(account_read(id(40), &[(OTHER_PROGRAM_ID, &[9])])));
    assert_eq!(
        empty,
        json!({ "accountIdHex": id_hex(40), "state": "empty" })
    );

    let definition = ok(status_of(nft_read(41, &definition_state("D", 1))));
    assert_eq!(
        definition,
        json!({ "accountIdHex": id_hex(41), "state": "definition" })
    );

    let master = ok(status_of(nft_read(42, &master_state(id(43), 3))));
    assert_eq!(
        master,
        json!({
            "accountIdHex": id_hex(42),
            "state": "master",
            "definitionIdHex": id_hex(43),
            "holdsNothing": false,
            "printBalanceRaw": "3",
        })
    );
    assert_eq!(
        ok(status_of(nft_read(44, &master_state(id(43), 0))))["holdsNothing"],
        true
    );

    let copy = ok(status_of(nft_read(45, &copy_state(id(43), false))));
    assert_eq!(
        copy,
        json!({
            "accountIdHex": id_hex(45),
            "state": "copy",
            "definitionIdHex": id_hex(43),
            "holdsNothing": true,
        })
    );
    assert_eq!(
        ok(status_of(nft_read(46, &copy_state(id(43), true))))["holdsNothing"],
        false
    );

    assert_error(
        status_of(account_read(id(47), &[(NFT_PROGRAM_ID, &[0xff])])),
        "invalid_account_data",
    );
}

#[test]
fn create_plan_writes_the_definition_and_its_master() {
    let plan = ok(create_nft_plan(create_request(25, 26)));
    assert_eq!(
        assert_plan(&plan, [id_hex(25), id_hex(26)], [true, true]),
        Message::NewDefinition {
            name: String::from("Art"),
            printable_supply: 3,
            metadata: metadata(MetadataStandard::Simple),
            master: id(26),
        }
    );

    let longest = ok(create_nft_plan(CreateNftPlanRequest {
        name: "x".repeat(MAX_NAME_LEN),
        printable_supply_raw: json!("340282366920938463463374607431768211455"),
        metadata_standard: String::from(" expanded "),
        uri: "u".repeat(MAX_URI_LEN),
        creators: "c".repeat(MAX_CREATORS_LEN),
        ..create_request(27, 28)
    }));
    assert_eq!(
        assert_plan(&longest, [id_hex(27), id_hex(28)], [true, true]),
        Message::NewDefinition {
            name: "x".repeat(MAX_NAME_LEN),
            printable_supply: u128::MAX,
            metadata: NftMetadata {
                standard: MetadataStandard::Expanded,
                uri: "u".repeat(MAX_URI_LEN),
                creators: "c".repeat(MAX_CREATORS_LEN),
            },
            master: id(28),
        }
    );
}

#[test]
fn holding_plans_root_at_the_signing_holding() {
    let initialize = ok(initialize_holding_plan(InitializeHoldingPlanRequest {
        nft_program_id: program(),
        definition_id: id_hex(38),
        holding_target_id: id_hex(39),
    }));
    assert_eq!(
        assert_plan(&initialize, [id_hex(39), id_hex(38)], [true, false]),
        Message::InitializeHolding { definition: id(38) }
    );

    let transfer = ok(transfer_plan(TransferPlanRequest {
        nft_program_id: program(),
        sender_holding_id: id_hex(40),
        recipient_holding_id: id_hex(41),
    }));
    assert_eq!(
        assert_plan(&transfer, [id_hex(40), id_hex(41)], [true, false]),
        Message::Transfer { to: id(41) }
    );

    let print = ok(print_plan(PrintPlanRequest {
        nft_program_id: program(),
        master_holding_id: id_hex(42),
        recipient_holding_id: id_hex(43),
    }));
    assert_eq!(
        assert_plan(&print, [id_hex(42), id_hex(43)], [true, false]),
        Message::PrintNft { to: id(43) }
    );

    let burn = ok(burn_plan(burn_request(json!("2"))));
    assert_eq!(
        assert_plan(&burn, [id_hex(71), id_hex(70)], [true, false]),
        Message::Burn { amount: 2 }
    );
}

#[test]
fn messages_use_nft_core_enum_order() {
    // Borsh writes the variant index first; the program decodes by it.
    let tag = |plan: NftResult| -> u8 {
        let bytes: Vec<u8> = ok(serde_json::from_value(ok(plan)["message"].clone()));
        bytes[0]
    };
    assert_eq!(tag(create_nft_plan(create_request(1, 2))), 0);
    assert_eq!(
        tag(initialize_holding_plan(InitializeHoldingPlanRequest {
            nft_program_id: program(),
            definition_id: id_hex(1),
            holding_target_id: id_hex(2),
        })),
        1
    );
    assert_eq!(
        tag(transfer_plan(TransferPlanRequest {
            nft_program_id: program(),
            sender_holding_id: id_hex(1),
            recipient_holding_id: id_hex(2),
        })),
        2
    );
    assert_eq!(
        tag(print_plan(PrintPlanRequest {
            nft_program_id: program(),
            master_holding_id: id_hex(1),
            recipient_holding_id: id_hex(2),
        })),
        3
    );
    assert_eq!(tag(burn_plan(burn_request(json!(1)))), 4);
}

#[test]
fn amounts_accept_boundaries_and_the_cli_quote_wrapper() {
    for (raw, expected) in [
        (json!(1), 1_u128),
        (json!(u64::MAX), u128::from(u64::MAX)),
        (json!("340282366920938463463374607431768211455"), u128::MAX),
        (json!("\" 42 \""), 42_u128),
    ] {
        let plan = ok(burn_plan(burn_request(raw)));
        assert_eq!(
            assert_plan(&plan, [id_hex(71), id_hex(70)], [true, false]),
            Message::Burn { amount: expected }
        );
    }
}

#[test]
fn amounts_reject_zero_overflow_negative_float_letters_and_empty() {
    for invalid in [
        json!(0),
        json!("0"),
        json!("340282366920938463463374607431768211456"),
        json!(-1),
        json!(1.5),
        json!("1e3"),
        json!("abc"),
        json!(""),
        json!(null),
    ] {
        assert_error(burn_plan(burn_request(invalid.clone())), "bad_amount");
        assert_error(
            create_nft_plan(CreateNftPlanRequest {
                printable_supply_raw: invalid,
                ..create_request(1, 2)
            }),
            "bad_amount",
        );
    }
}

#[test]
fn create_validation_rejects_bad_names_metadata_and_accounts() {
    for name in [String::new(), "x".repeat(MAX_NAME_LEN + 1)] {
        assert_error(
            create_nft_plan(CreateNftPlanRequest {
                name,
                ..create_request(1, 2)
            }),
            "invalid_name",
        );
    }
    assert_error(
        create_nft_plan(CreateNftPlanRequest {
            uri: "u".repeat(MAX_URI_LEN + 1),
            ..create_request(1, 2)
        }),
        "invalid_uri",
    );
    assert_error(
        create_nft_plan(CreateNftPlanRequest {
            creators: "c".repeat(MAX_CREATORS_LEN + 1),
            ..create_request(1, 2)
        }),
        "invalid_creators",
    );
    for standard in ["", "simplest", "Fancy"] {
        assert_error(
            create_nft_plan(CreateNftPlanRequest {
                metadata_standard: standard.to_owned(),
                ..create_request(1, 2)
            }),
            "invalid_metadata_standard",
        );
    }
    assert_error(
        create_nft_plan(create_request(3, 3)),
        "duplicate_account_id",
    );
    assert_error(
        create_nft_plan(CreateNftPlanRequest {
            nft_program_id: String::from("nope"),
            ..create_request(1, 2)
        }),
        "bad_request",
    );
}

#[test]
fn holding_plans_reject_self_recipients_and_bad_ids() {
    assert_error(
        transfer_plan(TransferPlanRequest {
            nft_program_id: program(),
            sender_holding_id: id_hex(67),
            recipient_holding_id: id_hex(67),
        }),
        "duplicate_account_id",
    );
    assert_error(
        print_plan(PrintPlanRequest {
            nft_program_id: program(),
            master_holding_id: id_hex(68),
            recipient_holding_id: id_hex(68),
        }),
        "duplicate_account_id",
    );
    for bad in [String::from("not-an-id"), id_hex(0xef).to_uppercase()] {
        assert_error(
            initialize_holding_plan(InitializeHoldingPlanRequest {
                nft_program_id: program(),
                definition_id: bad,
                holding_target_id: id_hex(69),
            }),
            "invalid_account_id",
        );
    }
}

// The ImageID of a real packaged binary is checked in integration_tests' nft_ffi.
#[test]
fn program_id_rejects_bad_hex_and_bytes_that_are_not_a_program_binary() {
    for elf in ["", "zz", "abc", "0x00"] {
        assert_error(
            program_id(ProgramIdRequest {
                elf: elf.to_owned(),
            }),
            "bad_request",
        );
    }
    // Valid hex, but neither a packaged binary nor a bare ELF.
    assert_error(
        program_id(ProgramIdRequest {
            elf: hex::encode(b"not a program binary"),
        }),
        "bad_request",
    );
}
