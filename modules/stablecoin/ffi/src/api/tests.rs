use clock_core::clock_actor;
use lee_core::account::Actor;
use serde_json::json;
use stablecoin_core::{compute_engine_pda, Message, Position, StablecoinState};

use super::{test_support::*, *};
use crate::account::account_id_hex;

#[test]
fn engine_reads_select_the_program_and_reject_truncation_or_trailing_bytes() {
    let mut request = DecodeProtocolParametersRequest {
        stablecoin_program_id: account_id_hex(PROGRAM),
        engine: engine_read(test_support::engine()),
    };
    let account = request.engine.account.as_mut().unwrap();
    let entry = account.actor_states[0].clone();
    account.actor_states[0].program = account_id_hex(ORACLE);
    assert_eq!(
        decode_protocol_parameters(request.clone())
            .unwrap_err()
            .code(),
        "not_initialized"
    );
    request
        .engine
        .account
        .as_mut()
        .unwrap()
        .actor_states
        .push(entry);
    assert_eq!(
        decode_protocol_parameters(request.clone()).unwrap()["tokenProgramIdHex"],
        account_id_hex(TOKEN)
    );
    request.engine.account.as_mut().unwrap().actor_states[1]
        .data
        .push_str("00");
    assert_eq!(
        decode_protocol_parameters(request.clone())
            .unwrap_err()
            .code(),
        "invalid_engine_data"
    );
    request.engine.id = account_id_hex(id(7));
    assert_eq!(
        decode_protocol_parameters(request).unwrap_err().code(),
        "account_read_failed"
    );
}

#[test]
fn freeze_signs_only_the_current_authority_at_its_stablecoin_seat() {
    let engine = test_support::engine();
    let authority = engine.parameters.freeze_authority_account_id;
    let mut request = FreezeAuthorityPlanRequest {
        stablecoin_program_id: account_id_hex(PROGRAM),
        freeze_authority_id: account_id_hex(authority),
        engine: engine_read(engine),
    };
    let plan = freeze_plan(request.clone()).unwrap();
    assert_eq!(
        plan["message"],
        json!(borsh::to_vec(&Message::Freeze).unwrap())
    );
    assert_eq!(
        plan["accountIds"],
        json!([
            account_id_hex(authority),
            account_id_hex(compute_engine_pda(PROGRAM))
        ])
    );
    assert_eq!(plan["signingRequirements"], json!([true, false]));
    request.freeze_authority_id = account_id_hex(id(1));
    assert_eq!(
        freeze_plan(request).unwrap_err().code(),
        "freeze_authority_mismatch"
    );
}

#[test]
fn missing_accounts_and_empty_twap_actors_only_allow_fee_refresh() {
    let e = test_support::engine();
    let oracle = e.parameters.market_price_oracle_id;
    let due = e.redemption.last_updated_at + e.parameters.minimum_milliseconds_between_rate_updates;
    for (exists, twap) in [
        (None, None),
        (Some(false), None),
        (Some(false), Some(ORACLE)),
        (Some(true), Some(ORACLE)),
    ] {
        let mut observation = read(Actor::new(oracle, ORACLE), vec![]);
        let account = observation.account.as_mut().unwrap();
        account.actor_states.clear();
        account.exists = exists;
        let strict = update_redemption_rate_plan(UpdateRedemptionRatePlanRequest {
            stablecoin_program_id: account_id_hex(PROGRAM),
            twap_oracle_program_id: twap.map(account_id_hex),
            engine: engine_read(e.clone()),
            market_price_oracle: observation.clone(),
            clock: clock(due),
        });
        assert_eq!(strict.unwrap_err().code(), "oracle_unavailable");

        let plan = refresh_globals_plan(RefreshGlobalsPlanRequest {
            stablecoin_program_id: account_id_hex(PROGRAM),
            twap_oracle_program_id: twap.map(account_id_hex),
            engine: engine_read(e.clone()),
            market_price_oracle: observation,
        })
        .unwrap();
        assert_eq!(
            plan["message"],
            json!(borsh::to_vec(&Message::RefreshGlobals {
                consult_oracle: false
            })
            .unwrap())
        );
        assert_eq!(
            plan["accountIds"][0],
            account_id_hex(compute_engine_pda(PROGRAM))
        );
        assert_eq!(
            plan["actorProgramIds"][1],
            account_id_hex(clock_actor().program_account_id)
        );
        assert_eq!(plan["signingRequirements"], json!(vec![false; 4]));
    }
}

#[test]
fn position_nonce_cannot_redirect_an_operation_to_the_owners_only_position() {
    let mut req =
        json!({"stablecoinProgramId":account_id_hex(PROGRAM),"ownerId":account_id_hex(id(7))});
    let ids = position_info(serde_json::from_value(req.clone()).unwrap()).unwrap();
    assert_eq!(ids["positionIdHex"], account_id_hex(id(7)));
    req["positionNonce"] = json!("0");
    assert_eq!(
        position_info(serde_json::from_value(req.clone()).unwrap()).unwrap(),
        ids
    );
    req["positionNonce"] = json!("1");
    assert!(serde_json::from_value::<PositionInfoRequest>(req).is_err());
}

#[test]
fn closing_a_position_uses_only_the_owner_and_requires_a_settled_position() {
    let owner = id(7);
    let position = Position {
        token_program_id: TOKEN,
        collateral_definition_id: id(4),
        collateral_amount: 0,
        normalized_debt_amount: 0,
        pending_burn: None,
    };
    let request = |pos: Position| ClosePositionPlanRequest {
        stablecoin_program_id: account_id_hex(PROGRAM),
        owner_id: account_id_hex(owner),
        position_nonce: (),
        position: read(
            Actor::new(owner, PROGRAM),
            StablecoinState::Position(pos).encode(),
        ),
    };
    let plan = close_position_plan(request(position.clone())).unwrap();
    assert_eq!(plan["accountIds"], json!([account_id_hex(owner)]));
    assert_eq!(plan["actorProgramIds"], json!([account_id_hex(PROGRAM)]));
    assert_eq!(plan["signingRequirements"], json!([true]));
    assert_eq!(
        close_position_plan(request(Position {
            normalized_debt_amount: 1,
            ..position
        }))
        .unwrap_err()
        .code(),
        "position_has_debt"
    );
}

#[test]
fn checked_pricing_matches_native_narrow_math_and_time_window() {
    use stablecoin_core::math::{
        compute_current_accumulated_rate, mul_div_ceil, FIXED_POINT_ONE,
        MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS,
    };

    use super::debt::{checked_accumulator, checked_debt_delta};
    const START: u64 = 1_000;
    for (anchor, rate, last, now) in [
        (FIXED_POINT_ONE, FIXED_POINT_ONE, START, START),
        (
            FIXED_POINT_ONE * 3 / 2,
            FIXED_POINT_ONE + 1_500_000_000_000_000,
            START,
            START + 100,
        ),
        (
            FIXED_POINT_ONE,
            FIXED_POINT_ONE + 1_500_000_000_000_000,
            START,
            START + MAXIMUM_COMPOUNDING_WINDOW_MILLISECONDS + 1,
        ),
        (u128::MAX, FIXED_POINT_ONE, START, START - 1),
    ] {
        assert_eq!(
            checked_accumulator(anchor, rate, last, now),
            Some(compute_current_accumulated_rate(anchor, rate, last, now))
        );
    }
    for amount in [0, 1, 3, 4, u64::MAX.into(), u128::MAX] {
        assert_eq!(
            checked_debt_delta(amount, FIXED_POINT_ONE * 3 / 2),
            Some(mul_div_ceil(
                amount,
                FIXED_POINT_ONE,
                FIXED_POINT_ONE * 3 / 2
            ))
        );
    }
    assert_eq!(
        checked_accumulator(FIXED_POINT_ONE, FIXED_POINT_ONE * 2, START, START + 40),
        None
    );
    assert_eq!(checked_debt_delta(0, 0), None);
}
