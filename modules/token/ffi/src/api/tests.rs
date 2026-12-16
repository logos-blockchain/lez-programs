use lee_core::account::AccountId;
use serde_json::{json, Value};
use token_core::{Message, TokenDefinition, TokenHolding, TokenState};

use super::{
    account_status, burn_plan, create_fungible_plan, decode_account, decode_definition,
    decode_holding, initialize_holding_plan, mint_plan, mint_with_authority_plan,
    set_authority_plan, set_authority_with_authority_plan, transfer_plan, BurnPlanRequest,
    CreateFungiblePlanRequest, DecodeAccountRequest, DecodeDefinitionRequest, DecodeHoldingRequest,
    InitializeHoldingPlanRequest, MintPlanRequest, MintWithAuthorityPlanRequest,
    SetAuthorityPlanRequest, SetAuthorityWithAuthorityPlanRequest, TransferPlanRequest,
};
use crate::account::{account_id_hex, account_read, AccountRead, ActorStateEntry, WalletAccount};

// Hex letters in both, so an uppercase spelling differs.
const TOKEN_PROGRAM_ID: AccountId = AccountId::new([0xab_u8; 32]);
const OTHER_PROGRAM_ID: AccountId = AccountId::new([0xcd_u8; 32]);

fn id(seed: u8) -> AccountId {
    AccountId::new([seed; 32])
}

fn id_hex(seed: u8) -> String {
    account_id_hex(id(seed))
}

fn token_program_id_hex() -> String {
    account_id_hex(TOKEN_PROGRAM_ID)
}

fn ok<T, E: core::fmt::Display>(result: Result<T, E>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{error}"),
    }
}

fn assert_error(result: super::TokenResult, expected: &str) {
    match result {
        Ok(value) => panic!("expected {expected}, got {value}"),
        Err(error) => assert_eq!(error.code(), expected),
    }
}

/// A read of `seed`'s account holding `state` under the token program.
fn token_read(seed: u8, state: &TokenState) -> AccountRead {
    account_read(id(seed), &[(TOKEN_PROGRAM_ID, &state.encode())])
}

fn definition_state(name: &str, total_supply: u128, authority: Option<AccountId>) -> TokenState {
    TokenState::Definition(TokenDefinition {
        name: name.to_owned(),
        total_supply,
        authority,
    })
}

fn holding_state(definition: AccountId, balance: u128) -> TokenState {
    TokenState::Holding(TokenHolding {
        definition_id: definition,
        balance,
    })
}

fn decode_account_of(read: AccountRead) -> super::TokenResult {
    decode_account(DecodeAccountRequest {
        token_program_id: token_program_id_hex(),
        account: read,
    })
}

fn status_of(read: AccountRead) -> super::TokenResult {
    account_status(DecodeAccountRequest {
        token_program_id: token_program_id_hex(),
        account: read,
    })
}

/// Checks a plan's transaction shape and returns its decoded message.
fn assert_plan<const N: usize>(
    plan: &Value,
    expected_account_ids: [String; N],
    expected_signers: [bool; N],
) -> Message {
    assert_eq!(plan["programId"], token_program_id_hex());
    assert_eq!(plan["accountIds"], json!(Vec::from(expected_account_ids)));
    assert_eq!(plan["rootMention"], 0);
    assert_eq!(
        plan["signingRequirements"],
        json!(Vec::from(expected_signers))
    );
    assert_eq!(
        plan["actorPrograms"],
        json!(vec![token_program_id_hex(); N])
    );
    let bytes: Vec<u8> = ok(serde_json::from_value(plan["message"].clone()));
    ok(borsh::from_slice::<Message>(&bytes))
}

fn transfer_request(amount_raw: Value) -> TransferPlanRequest {
    TransferPlanRequest {
        token_program_id: token_program_id_hex(),
        sender_holding_id: id_hex(80),
        recipient_holding_id: id_hex(81),
        amount_raw,
    }
}

#[test]
fn definition_decode_reports_the_authority_and_exact_supply() {
    let authority = id(3);
    let mintable = ok(decode_definition(DecodeDefinitionRequest {
        token_program_id: token_program_id_hex(),
        definition: token_read(1, &definition_state("Pebble", u128::MAX, Some(authority))),
    }));
    assert_eq!(mintable["accountType"], "definition");
    assert_eq!(mintable["kind"], "fungible");
    assert_eq!(mintable["accountIdHex"], id_hex(1));
    assert_eq!(mintable["accountId"], id(1).to_string());
    assert_eq!(mintable["name"], "Pebble");
    assert_eq!(mintable["totalSupplyRaw"], u128::MAX.to_string());
    assert_eq!(mintable["mintAuthorityId"], authority.to_string());
    assert_eq!(mintable["mintAuthorityIdHex"], account_id_hex(authority));

    let fixed = ok(decode_definition(DecodeDefinitionRequest {
        token_program_id: token_program_id_hex(),
        definition: token_read(2, &definition_state("Fixed", 0, None)),
    }));
    assert_eq!(fixed["totalSupplyRaw"], "0");
    assert!(fixed["mintAuthorityId"].is_null());
    assert!(fixed["mintAuthorityIdHex"].is_null());
}

#[test]
fn holding_decode_reports_its_definition_and_exact_balance() {
    let definition = id(9);
    let holding = ok(decode_holding(DecodeHoldingRequest {
        token_program_id: token_program_id_hex(),
        holding: token_read(5, &holding_state(definition, u128::MAX)),
    }));
    assert_eq!(holding["accountType"], "holding");
    assert_eq!(holding["kind"], "fungible");
    assert_eq!(holding["accountIdHex"], id_hex(5));
    assert_eq!(holding["definitionId"], definition.to_string());
    assert_eq!(holding["definitionIdHex"], account_id_hex(definition));
    assert_eq!(holding["balanceRaw"], u128::MAX.to_string());
}

#[test]
fn decode_rejects_malformed_truncated_trailing_and_wrong_variant_state() {
    let valid = definition_state("Exact", 17, None).encode();
    let mut truncated = valid.clone();
    assert!(truncated.pop().is_some());
    let mut trailing = valid;
    trailing.push(0);

    for bytes in [truncated, trailing, vec![u8::MAX], vec![0]] {
        assert_error(
            decode_definition(DecodeDefinitionRequest {
                token_program_id: token_program_id_hex(),
                definition: account_read(id(13), &[(TOKEN_PROGRAM_ID, &bytes)]),
            }),
            "invalid_account_data",
        );
    }

    assert_error(
        decode_definition(DecodeDefinitionRequest {
            token_program_id: token_program_id_hex(),
            definition: token_read(14, &holding_state(id(15), 1)),
        }),
        "invalid_definition_data",
    );
    assert_error(
        decode_holding(DecodeHoldingRequest {
            token_program_id: token_program_id_hex(),
            holding: token_read(16, &definition_state("Def", 1, None)),
        }),
        "invalid_holding_data",
    );
}

#[test]
fn discovery_decodes_either_state_and_refuses_accounts_without_one() {
    let holding = ok(decode_account_of(token_read(19, &holding_state(id(18), 1))));
    assert_eq!(holding["accountType"], "holding");
    let definition = ok(decode_account_of(token_read(
        20,
        &definition_state("D", 1, None),
    )));
    assert_eq!(definition["accountType"], "definition");

    assert_error(
        decode_account_of(account_read(id(21), &[])),
        "token_program_mismatch",
    );
    assert_error(
        decode_account_of(account_read(id(22), &[(TOKEN_PROGRAM_ID, &[])])),
        "token_program_mismatch",
    );
}

#[test]
fn decode_picks_the_token_entry_among_other_programs_states() {
    let state = holding_state(id(30), 7).encode();
    let read = account_read(
        id(31),
        &[(OTHER_PROGRAM_ID, &[1, 2, 3]), (TOKEN_PROGRAM_ID, &state)],
    );
    let holding = ok(decode_account_of(read));
    assert_eq!(holding["balanceRaw"], "7");

    // Only another program's state: not a token account, whatever its bytes are.
    assert_error(
        decode_account_of(account_read(id(32), &[(OTHER_PROGRAM_ID, &state)])),
        "token_program_mismatch",
    );
}

#[test]
fn decode_rejects_failed_reads_bad_identifiers_and_malformed_reads() {
    assert_error(
        decode_holding(DecodeHoldingRequest {
            token_program_id: token_program_id_hex(),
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
            token_program_id: String::from("not-a-program-id"),
            holding: token_read(24, &holding_state(id(25), 1)),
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
    let program = token_program_id_hex();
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
        read("0x1", vec![]),
        read("0", vec![entry("zz", "")]),
        read("0", vec![entry(&program.to_uppercase(), "")]),
        read("0", vec![entry(&program, "abc")]),
        read("0", vec![entry(&program, "ZZ")]),
        read("0", vec![entry(&program, "00"), entry(&program, "00")]),
    ] {
        assert_error(decode_account_of(malformed), "bad_request");
    }
}

#[test]
fn account_status_reports_empty_definition_and_holding() {
    let empty = ok(status_of(account_read(id(40), &[(OTHER_PROGRAM_ID, &[9])])));
    assert_eq!(
        empty,
        json!({ "accountIdHex": id_hex(40), "state": "empty" })
    );

    let definition = ok(status_of(token_read(41, &definition_state("D", 1, None))));
    assert_eq!(
        definition,
        json!({ "accountIdHex": id_hex(41), "state": "definition" })
    );

    let holding = ok(status_of(token_read(42, &holding_state(id(43), 0))));
    assert_eq!(
        holding,
        json!({
            "accountIdHex": id_hex(42),
            "state": "holding",
            "definitionIdHex": id_hex(43),
        })
    );

    assert_error(
        status_of(account_read(id(44), &[(TOKEN_PROGRAM_ID, &[0xff])])),
        "invalid_account_data",
    );
}

#[test]
fn create_plan_covers_fixed_self_and_external_authority() {
    let definition = id(25);
    let self_plan = ok(create_fungible_plan(CreateFungiblePlanRequest {
        token_program_id: token_program_id_hex(),
        definition_target_id: account_id_hex(definition),
        holding_target_id: id_hex(26),
        name: String::from("Self"),
        total_supply_raw: json!(u64::MAX),
        mint_authority: String::from("self"),
    }));
    assert_eq!(
        assert_plan(&self_plan, [id_hex(25), id_hex(26)], [true, true]),
        Message::NewDefinition {
            name: String::from("Self"),
            total_supply: u128::from(u64::MAX),
            mint_authority: Some(definition),
            holding: id(26),
        }
    );

    let fixed_plan = ok(create_fungible_plan(CreateFungiblePlanRequest {
        token_program_id: token_program_id_hex(),
        definition_target_id: id_hex(27),
        holding_target_id: id_hex(28),
        name: String::from("Fixed"),
        total_supply_raw: json!(0),
        mint_authority: String::from("none"),
    }));
    assert_eq!(
        assert_plan(&fixed_plan, [id_hex(27), id_hex(28)], [true, true]),
        Message::NewDefinition {
            name: String::from("Fixed"),
            total_supply: 0,
            mint_authority: None,
            holding: id(28),
        }
    );

    let external_plan = ok(create_fungible_plan(CreateFungiblePlanRequest {
        token_program_id: token_program_id_hex(),
        definition_target_id: id_hex(30),
        holding_target_id: id_hex(31),
        name: "x".repeat(token_core::MAX_NAME_LEN),
        total_supply_raw: json!("340282366920938463463374607431768211455"),
        mint_authority: id_hex(29),
    }));
    assert_eq!(
        assert_plan(&external_plan, [id_hex(30), id_hex(31)], [true, true]),
        Message::NewDefinition {
            name: "x".repeat(token_core::MAX_NAME_LEN),
            total_supply: u128::MAX,
            mint_authority: Some(id(29)),
            holding: id(31),
        }
    );
}

#[test]
fn initialize_transfer_and_burn_plans_root_at_the_signing_holding() {
    let initialize = ok(initialize_holding_plan(InitializeHoldingPlanRequest {
        token_program_id: token_program_id_hex(),
        definition_id: id_hex(38),
        holding_target_id: id_hex(39),
    }));
    assert_eq!(
        assert_plan(&initialize, [id_hex(39), id_hex(38)], [true, false]),
        Message::InitializeHolding { definition: id(38) }
    );

    let transfer = ok(transfer_plan(TransferPlanRequest {
        token_program_id: token_program_id_hex(),
        sender_holding_id: id_hex(40),
        recipient_holding_id: id_hex(41),
        amount_raw: json!("9"),
    }));
    assert_eq!(
        assert_plan(&transfer, [id_hex(40), id_hex(41)], [true, false]),
        Message::Transfer {
            to: id(41),
            amount: 9,
        }
    );

    let burn = ok(burn_plan(BurnPlanRequest {
        token_program_id: token_program_id_hex(),
        definition_id: id_hex(42),
        holding_id: id_hex(43),
        amount_raw: json!("11"),
    }));
    assert_eq!(
        assert_plan(&burn, [id_hex(43), id_hex(42)], [true, false]),
        Message::Burn { amount: 11 }
    );
}

#[test]
fn mint_plans_root_at_the_signing_authority() {
    let mint = ok(mint_plan(MintPlanRequest {
        token_program_id: token_program_id_hex(),
        definition_id: id_hex(44),
        holding_id: id_hex(45),
        amount_raw: json!("13"),
    }));
    assert_eq!(
        assert_plan(&mint, [id_hex(44), id_hex(45)], [true, false]),
        Message::Mint {
            definition: id(44),
            to: id(45),
            amount: 13,
        }
    );

    let mint = ok(mint_with_authority_plan(MintWithAuthorityPlanRequest {
        token_program_id: token_program_id_hex(),
        definition_id: id_hex(46),
        holding_id: id_hex(47),
        authority_id: id_hex(48),
        amount_raw: json!("17"),
    }));
    assert_eq!(
        assert_plan(
            &mint,
            [id_hex(48), id_hex(46), id_hex(47)],
            [true, false, false]
        ),
        Message::Mint {
            definition: id(46),
            to: id(47),
            amount: 17,
        }
    );

    // An authority minting into its own holding: named once, signing.
    let mint = ok(mint_with_authority_plan(MintWithAuthorityPlanRequest {
        token_program_id: token_program_id_hex(),
        definition_id: id_hex(46),
        holding_id: id_hex(48),
        authority_id: id_hex(48),
        amount_raw: json!("19"),
    }));
    assert_eq!(
        assert_plan(&mint, [id_hex(48), id_hex(46)], [true, false]),
        Message::Mint {
            definition: id(46),
            to: id(48),
            amount: 19,
        }
    );
}

#[test]
fn authority_plans_rotate_renounce_and_route_through_the_authority() {
    let rotate = ok(set_authority_plan(SetAuthorityPlanRequest {
        token_program_id: token_program_id_hex(),
        definition_id: id_hex(50),
        new_authority: id_hex(49),
    }));
    assert_eq!(
        assert_plan(&rotate, [id_hex(50)], [true]),
        Message::SetAuthority {
            definition: id(50),
            new_authority: Some(id(49)),
        }
    );

    let renounce = ok(set_authority_plan(SetAuthorityPlanRequest {
        token_program_id: token_program_id_hex(),
        definition_id: id_hex(51),
        new_authority: String::from("none"),
    }));
    assert_eq!(
        assert_plan(&renounce, [id_hex(51)], [true]),
        Message::SetAuthority {
            definition: id(51),
            new_authority: None,
        }
    );

    let back_to_self = ok(set_authority_with_authority_plan(
        SetAuthorityWithAuthorityPlanRequest {
            token_program_id: token_program_id_hex(),
            definition_id: id_hex(52),
            authority_id: id_hex(53),
            new_authority: String::from("self"),
        },
    ));
    assert_eq!(
        assert_plan(&back_to_self, [id_hex(53), id_hex(52)], [true, false]),
        Message::SetAuthority {
            definition: id(52),
            new_authority: Some(id(52)),
        }
    );
}

#[test]
fn messages_use_token_core_enum_order() {
    // Borsh writes the variant index first; the program decodes by it.
    let tag = |plan: Value| -> u8 {
        let bytes: Vec<u8> = ok(serde_json::from_value(plan["message"].clone()));
        bytes[0]
    };
    let program = token_program_id_hex;
    let plans = [
        (
            create_fungible_plan(CreateFungiblePlanRequest {
                token_program_id: program(),
                definition_target_id: id_hex(1),
                holding_target_id: id_hex(2),
                name: String::from("T"),
                total_supply_raw: json!(1),
                mint_authority: String::from("none"),
            }),
            0,
        ),
        (
            initialize_holding_plan(InitializeHoldingPlanRequest {
                token_program_id: program(),
                definition_id: id_hex(1),
                holding_target_id: id_hex(2),
            }),
            1,
        ),
        (transfer_plan(transfer_request(json!(1))), 2),
        (
            burn_plan(BurnPlanRequest {
                token_program_id: program(),
                definition_id: id_hex(1),
                holding_id: id_hex(2),
                amount_raw: json!(1),
            }),
            3,
        ),
        (
            mint_plan(MintPlanRequest {
                token_program_id: program(),
                definition_id: id_hex(1),
                holding_id: id_hex(2),
                amount_raw: json!(1),
            }),
            4,
        ),
        (
            set_authority_plan(SetAuthorityPlanRequest {
                token_program_id: program(),
                definition_id: id_hex(1),
                new_authority: String::from("none"),
            }),
            5,
        ),
    ];
    for (plan, expected) in plans {
        assert_eq!(tag(ok(plan)), expected);
    }
}

#[test]
fn amount_parser_accepts_exact_boundaries_and_cli_quote_wrapper() {
    for (raw, expected) in [
        (json!(0), 0_u128),
        (json!(1), 1_u128),
        (json!(u64::MAX), u128::from(u64::MAX)),
        (json!("340282366920938463463374607431768211455"), u128::MAX),
        (json!("\"42\""), 42_u128),
        (json!("\" 42 \""), 42_u128),
    ] {
        let plan = ok(transfer_plan(transfer_request(raw)));
        assert_eq!(
            assert_plan(&plan, [id_hex(80), id_hex(81)], [true, false]),
            Message::Transfer {
                to: id(81),
                amount: expected,
            }
        );
    }
}

#[test]
fn amount_parser_rejects_overflow_negative_float_exponent_letters_and_empty() {
    let exponent_number: Value = ok(serde_json::from_str("1e3"));
    for invalid in [
        json!("340282366920938463463374607431768211456"),
        json!(-1),
        json!(1.5),
        exponent_number,
        json!("1e3"),
        json!("abc"),
        json!(""),
        json!("\"\""),
        json!(null),
    ] {
        assert_error(transfer_plan(transfer_request(invalid)), "bad_amount");
    }
}

#[test]
fn planner_validation_rejects_bad_authorities_names_and_account_ids() {
    let create = |definition: String, holding: String, name: String, authority: &str| {
        create_fungible_plan(CreateFungiblePlanRequest {
            token_program_id: token_program_id_hex(),
            definition_target_id: definition,
            holding_target_id: holding,
            name,
            total_supply_raw: json!(1),
            mint_authority: authority.to_owned(),
        })
    };

    for authority in ["", "invalid", &"00".repeat(32)] {
        assert_error(
            create(id_hex(61), id_hex(62), String::from("T"), authority),
            "invalid_authority",
        );
    }
    assert_error(
        create("00".repeat(32), id_hex(63), String::from("T"), "self"),
        "invalid_authority",
    );
    for name in [String::new(), "x".repeat(token_core::MAX_NAME_LEN + 1)] {
        assert_error(create(id_hex(61), id_hex(62), name, "none"), "invalid_name");
    }
    assert_error(
        create(id_hex(61), id_hex(61), String::from("T"), "none"),
        "duplicate_account_id",
    );

    // Malformed, wrong-length and all-zero authority ids alike.
    for authority in [
        String::from("not-an-id"),
        id_hex(68)[..62].to_owned(),
        format!("{}00", id_hex(68)),
        "00".repeat(32),
    ] {
        assert_error(
            mint_with_authority_plan(MintWithAuthorityPlanRequest {
                token_program_id: token_program_id_hex(),
                definition_id: id_hex(64),
                holding_id: id_hex(65),
                authority_id: authority.clone(),
                amount_raw: json!(1),
            }),
            "invalid_authority",
        );
        assert_error(
            set_authority_with_authority_plan(SetAuthorityWithAuthorityPlanRequest {
                token_program_id: token_program_id_hex(),
                definition_id: id_hex(64),
                authority_id: authority,
                new_authority: String::from("none"),
            }),
            "invalid_authority",
        );
    }
    // The definition is never its own external authority, nor a holding.
    for (holding, authority) in [(id_hex(65), id_hex(64)), (id_hex(64), id_hex(65))] {
        assert_error(
            mint_with_authority_plan(MintWithAuthorityPlanRequest {
                token_program_id: token_program_id_hex(),
                definition_id: id_hex(64),
                holding_id: holding,
                authority_id: authority,
                amount_raw: json!(1),
            }),
            "duplicate_account_id",
        );
    }
    assert_error(
        set_authority_with_authority_plan(SetAuthorityWithAuthorityPlanRequest {
            token_program_id: token_program_id_hex(),
            definition_id: id_hex(66),
            authority_id: id_hex(66),
            new_authority: String::from("none"),
        }),
        "duplicate_account_id",
    );
    assert_error(
        transfer_plan(TransferPlanRequest {
            token_program_id: token_program_id_hex(),
            sender_holding_id: id_hex(67),
            recipient_holding_id: id_hex(67),
            amount_raw: json!(1),
        }),
        "duplicate_account_id",
    );

    for bad in [String::from("not-an-id"), id_hex(0xef).to_uppercase()] {
        assert_error(
            initialize_holding_plan(InitializeHoldingPlanRequest {
                token_program_id: token_program_id_hex(),
                definition_id: bad,
                holding_target_id: id_hex(69),
            }),
            "invalid_account_id",
        );
    }
}
