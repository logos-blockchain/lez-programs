//! Submit the module's exact actor grants and message bytes to the real guests.

use std::collections::BTreeSet;

use clock_core::clock_actor;
use integration_tests::{account, tick, TestSigner};
use lee::{
    public_transaction::Message as TransactionMessage, test_utils::witness_for, PublicTransaction,
};
use lee_core::{
    account::{AccountId, Actor},
    execution_state::Authority,
};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use stablecoin_core::Message;
use stablecoin_ffi::api;

use super::harness::*;

fn id(account: AccountId) -> String {
    hex::encode(account.value())
}

fn read(world: &World, address: AccountId) -> Value {
    let account = world.state.get_account_by_id(address);
    let states: Vec<_> = account
        .data
        .actor_states
        .iter()
        .map(|(program, data)| json!({"program": id(*program), "data": hex::encode(data)}))
        .collect();
    json!({"id": id(address), "status": "ok", "account": {
        "exists": world.state.get_account_by_id_ref(address).is_some(),
        "nonce": account.nonce.0.to_string(), "actor_states": states
    }})
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WalletPlan {
    account_ids: Vec<String>,
    actor_program_ids: Vec<String>,
    signing_requirements: Vec<bool>,
    root_mention: usize,
    message: Vec<u8>,
}

fn execute(world: &mut World, plan: Value, signers: &[&TestSigner]) {
    let WalletPlan {
        account_ids: ids,
        actor_program_ids: programs,
        signing_requirements: grants,
        root_mention,
        message: bytes,
    } = serde_json::from_value(plan).expect("complete wallet plan");
    let parse = |s: &str| {
        AccountId::new(
            hex::decode(s)
                .expect("hex address")
                .try_into()
                .expect("32 bytes"),
        )
    };
    assert_eq!(ids.len(), programs.len());
    assert_eq!(ids.len(), grants.len());
    let actors: Vec<_> = ids
        .iter()
        .zip(&programs)
        .map(|(a, p)| Actor::new(parse(a), parse(p)))
        .collect();
    let granted: BTreeSet<_> = actors
        .iter()
        .zip(&grants)
        .filter_map(|(a, g)| g.then_some(a.account_id))
        .collect();
    assert_eq!(granted, signers.iter().map(|k| account(k)).collect());
    let declared = actors.iter().copied().zip(grants).map(|(actor, grant)| {
        (
            actor,
            if grant {
                Authority::Signer
            } else {
                Authority::None
            },
        )
    });
    let nonces = granted
        .into_iter()
        .map(|id| (id, world.state.get_account_by_id(id).nonce))
        .collect();
    let message: Message = borsh::from_slice(&bytes).expect("stablecoin root message");
    let root = *actors.get(root_mention).expect("declared root actor");
    let tx =
        TransactionMessage::try_new(root, declared, nonces, &message).expect("valid transaction");
    let witness = witness_for(&tx, signers);
    world
        .state
        .transition_from_public_transaction(&PublicTransaction::new(tx, witness), 1, 0)
        .unwrap_or_else(|err| panic!("{message:?} failed: {err:?}"));
    assert!(engine(world).pending.is_none());
}

fn global(world: &World) -> Value {
    json!({
        "stablecoinProgramId": id(world.stablecoin), "engine": read(world, engine_id(world)),
        "clock": read(world, clock_actor().account_id), "marketPriceOracle": read(world, price_account_id(world)),
        "twapOracleProgramId": id(world.oracle),
        "adminId": id(account(&world.admin)), "freezeAuthorityId": id(account(&world.freeze_authority))
    })
}

fn position_request(world: &World, user: &User, amount: u128) -> Value {
    let mut request = global(world);
    let fields = json!({
        "ownerId": id(user.id()), "position": read(world, user.id()),
        "userCollateralHoldingId": id(user.collateral_id()),
        "userCollateralHolding": read(world, user.collateral_id()),
        "userStablecoinHoldingId": id(user.stable_id()),
        "userStablecoinHolding": read(world, user.stable_id()),
        "vault": read(world, vault_id(world, user.id())),
        "stablecoinDefinition": read(world, definition_id(world)),
        "amount": amount.to_string(), "initialCollateralAmount": amount.to_string()
    });
    add_fields(&mut request, fields);
    request
}

fn add_fields(request: &mut Value, fields: Value) {
    let Value::Object(fields) = fields else {
        panic!("expected request fields")
    };
    request
        .as_object_mut()
        .expect("request object")
        .extend(fields);
}

fn plan<T: DeserializeOwned>(
    operation: fn(T) -> api::StablecoinResult,
    request: Value,
) -> api::StablecoinResult {
    operation(serde_json::from_value(request).expect("valid planner request"))
}

#[test]
fn wallet_plans_settle_with_their_declared_grants() {
    let mut world = world();
    let args = initialize_args(&world);
    let mut init = global(&world);
    let fields = json!({
        "tokenProgramId": id(world.token), "collateralDefinitionId": id(world.collateral_definition),
        "collateralDefinition": read(&world, world.collateral_definition),
        "marketPriceOracleProgramId": id(world.oracle), "marketPriceOracleId": id(price_account_id(&world)),
        "initialStabilityFeePerMillisecond": args.initial_stability_fee_per_millisecond.to_string(),
        "initialControllerProportionalGain": args.initial_controller_proportional_gain.to_string(),
        "initialControllerIntegralGain": args.initial_controller_integral_gain.to_string(),
        "initialMinimumCollateralizationRatio": args.initial_minimum_collateralization_ratio.to_string(),
        "minimumMillisecondsBetweenRateUpdates": args.minimum_milliseconds_between_rate_updates.to_string(),
        "maximumOraclePriceAgeMilliseconds": args.maximum_oracle_price_age_milliseconds.to_string(),
        "initialRedemptionPrice": args.initial_redemption_price.to_string(), "stablecoinName": args.stablecoin_name,
        "minimumDebtAmount": args.minimum_debt_amount.to_string(), "debtCeiling": args.debt_ceiling.to_string()
    });
    add_fields(&mut init, fields);

    // Build from current wallet reads before borrowing the world for submission.
    macro_rules! submit {
        ($op:ident, $request:expr, $signers:expr) => {{
            let plan = plan(api::$op, $request).expect(stringify!($op));
            execute(&mut world, plan, $signers);
        }};
    }
    let header = world.program_key.clone();
    let admin = world.admin.clone();
    let guardian = world.freeze_authority.clone();
    submit!(initialize_program_plan, init, &[&header]);
    submit!(freeze_plan, global(&world), &[&guardian]);
    assert!(engine(&world).parameters.is_frozen);
    submit!(unfreeze_plan, global(&world), &[&guardian]);
    let mut limits = global(&world);
    add_fields(
        &mut limits,
        json!({"minimumDebtAmount": "20", "debtCeiling": "1000"}),
    );
    submit!(set_debt_limits_plan, limits, &[&admin]);
    assert_eq!(engine(&world).parameters.debt_ceiling, 1000);

    let user = user(&mut world, 20, 1_500);
    submit!(
        open_position_plan,
        position_request(&world, &user, 1_000),
        &[&user.owner, &user.collateral]
    );
    submit!(
        deposit_collateral_plan,
        position_request(&world, &user, 500),
        &[&user.owner, &user.collateral]
    );
    assert_eq!(holding_balance(&world, vault_id(&world, user.id())), 1_500);
    for (amount, error) in [(19, "debt_below_minimum"), (1_001, "debt_ceiling_exceeded")] {
        let request = position_request(&world, &user, amount);
        assert_eq!(
            plan(api::generate_debt_plan, request)
                .expect_err("outside debt limits")
                .code(),
            error
        );
    }
    submit!(
        generate_debt_plan,
        position_request(&world, &user, 100),
        &[&user.owner]
    );
    assert_eq!(holding_balance(&world, user.stable_id()), 100);
    let too_much = position_request(&world, &user, 1_351);
    assert_eq!(
        plan(api::withdraw_collateral_plan, too_much)
            .expect_err("undercollateralized")
            .code(),
        "position_undercollateralized"
    );
    let dust = position_request(&world, &user, 81);
    assert_eq!(
        plan(api::repay_debt_plan, dust)
            .expect_err("remaining debt below floor")
            .code(),
        "debt_below_minimum"
    );
    submit!(
        repay_debt_plan,
        position_request(&world, &user, u128::MAX),
        &[&user.owner, &user.stable]
    );
    assert_eq!(holding_balance(&world, user.stable_id()), 0);
    submit!(
        withdraw_collateral_plan,
        position_request(&world, &user, 1_500),
        &[&user.owner]
    );
    assert_eq!(holding_balance(&world, user.collateral_id()), 1_500);
    submit!(
        close_position_plan,
        position_request(&world, &user, 0),
        &[&user.owner]
    );
    assert!(position(&world, user.id()).is_none());

    submit!(refresh_globals_plan, global(&world), &[]);
    tick(&mut world.state, T0 + 2_000);
    publish_price(&mut world, 2 * ORACLE_ONE);
    submit!(update_redemption_rate_plan, global(&world), &[]);
    submit!(accrue_stability_fee_plan, global(&world), &[]);
    assert_eq!(engine(&world).redemption.last_updated_at, T0 + 2_000);
    assert_eq!(engine(&world).fee.last_accrued_at, T0 + 2_000);
}

#[test]
fn admin_plans_use_current_roles_and_parameter_bands() {
    let mut world = world();
    initialize(&mut world);
    let admin = world.admin.clone();
    let guardian = world.freeze_authority.clone();
    macro_rules! request {
        ($fields:expr) => {{
            let mut req = global(&world);
            add_fields(&mut req, $fields);
            req
        }};
    }
    macro_rules! apply {
        ($op:ident, $fields:expr) => {{
            let plan = plan(api::$op, request!($fields)).expect(stringify!($op));
            execute(&mut world, plan, &[&admin]);
        }};
    }
    let unit = stablecoin_core::FIXED_POINT_ONE;
    let invalid_fee = request!(json!({"newRate": (unit - 1).to_string()}));
    assert_eq!(
        plan(api::set_stability_fee_per_millisecond_plan, invalid_fee)
            .expect_err("rate below one")
            .code(),
        "stability_fee_out_of_band"
    );
    apply!(
        set_stability_fee_per_millisecond_plan,
        json!({"newRate": unit.to_string()})
    );
    apply!(
        set_minimum_collateralization_ratio_plan,
        json!({"newRatio": (unit * 2).to_string()})
    );
    apply!(
        set_controller_gains_plan,
        json!({"newProportionalGain": "7", "newIntegralGain": "9"})
    );
    apply!(
        set_timing_parameters_plan,
        json!({"newMinimumMillisecondsBetweenRateUpdates": "2000",
        "newMaximumOraclePriceAgeMilliseconds": "9999"})
    );
    let oracle = price_account_id(&world);
    apply!(
        set_market_price_oracle_plan,
        json!({"newOracleId": id(oracle), "newOracleProgramId": id(world.oracle),
        "newOracle": read(&world, oracle)})
    );
    apply!(
        set_freeze_authority_plan,
        json!({"newFreezeAuthorityId": id(account(&admin))})
    );
    assert_eq!(
        plan(api::freeze_plan, global(&world))
            .expect_err("previous freeze authority")
            .code(),
        "freeze_authority_mismatch"
    );
    apply!(
        set_admin_plan,
        json!({"newAdminId": id(account(&guardian))})
    );
    let stale = request!(json!({"minimumDebtAmount":"10","debtCeiling":"1000"}));
    assert_eq!(
        plan(api::set_debt_limits_plan, stale)
            .expect_err("previous admin")
            .code(),
        "admin_mismatch"
    );
    let params = engine(&world).parameters;
    assert_eq!(params.admin_account_id, account(&guardian));
    assert_eq!(params.freeze_authority_account_id, account(&admin));
    assert_eq!(params.minimum_collateralization_ratio, unit * 2);
    assert_eq!(params.controller_integral_gain, 9);
    assert_eq!(params.maximum_oracle_price_age_milliseconds, 9999);
}

#[test]
fn discovery_verifies_the_binary_against_the_deployed_loader_actor() {
    let world = world();
    let discover = |binary: &[u8]| {
        plan(
            api::program_info,
            json!({
                "stablecoinProgramId": id(world.stablecoin), "elf": hex::encode(binary),
                "programHeader": read(&world, world.stablecoin),
            }),
        )
    };
    let info = discover(stablecoin_methods::STABLECOIN_ELF).expect("stablecoin header matches");
    assert_eq!(
        info.get("imageIdHex").and_then(Value::as_str),
        Some(
            hex::encode(
                stablecoin_methods::STABLECOIN_ID
                    .map(u32::to_le_bytes)
                    .concat()
            )
            .as_str()
        )
    );
    assert_eq!(
        discover(token_methods::TOKEN_ELF)
            .expect_err("different program")
            .code(),
        "program_binary_mismatch"
    );
}

#[test]
fn opaque_oracle_setter_and_keeper_plans_settle() {
    check_custom_oracle(0xff, false);
}

#[test]
fn custom_oracle_with_twap_shaped_storage_uses_its_live_reply() {
    // This storage version coincides with TWAP's Price discriminant.
    check_custom_oracle(2, true);
}

#[test]
fn stateless_oracle_on_an_existing_account_can_answer_both_keeper_plans() {
    // Deploy the source at the collateral definition. Its stateless actor on the
    // stablecoin definition can then quote the pair from its own address alone.
    let mut world = world_with_source_at(account(&collateral_definition_key()));
    initialize(&mut world);
    let source = Actor::new(definition_id(&world), world.collateral_definition);
    let account = world
        .state
        .get_account_by_id_ref(source.account_id)
        .expect("token account");
    assert!(account
        .data
        .actor_state(source.program_account_id)
        .is_empty());
    check_custom_oracle_plans(world, source);
}

fn check_custom_oracle(version: u8, collides: bool) {
    let mut world = world();
    initialize(&mut world);
    let source = source_actor();
    let price = twap_oracle_core::OraclePrice {
        base_asset: definition_id(&world),
        quote_asset: world.collateral_definition,
        price: 2 * ORACLE_ONE,
        timestamp: T0,
        source_id: source.account_id,
        confidence_interval: 0,
    };
    publish_opaque_price(&mut world, version, price);
    let account = world.state.get_account_by_id(source.account_id);
    let storage = account.data.actor_state(source.program_account_id);
    let decoded = borsh::from_slice::<twap_oracle_core::OracleState>(storage);
    if collides {
        let twap_oracle_core::OracleState::Price(false_price) = decoded.expect("valid TWAP bytes")
        else {
            panic!("expected a TWAP price");
        };
        assert_ne!(false_price.base_asset, definition_id(&world));
        assert_ne!(false_price.base_asset, world.collateral_definition);
    } else {
        assert!(decoded.is_err());
    }
    check_custom_oracle_plans(world, source);
}

fn check_custom_oracle_plans(mut world: World, source: Actor) {
    let mut setter = global(&world);
    add_fields(
        &mut setter,
        json!({
            "newOracleId": id(source.account_id), "newOracleProgramId": id(source.program_account_id),
            "newOracle": read(&world, source.account_id)
        }),
    );
    let admin = world.admin.clone();
    let setter = plan(api::set_market_price_oracle_plan, setter).expect("bind opaque producer");
    execute(&mut world, setter, &[&admin]);
    let parameters = engine(&world).parameters;
    assert_eq!(parameters.market_price_oracle_id, source.account_id);
    assert_eq!(
        parameters.market_price_oracle_program_id,
        source.program_account_id
    );

    let keeper = |world: &World| {
        let mut request = global(world);
        add_fields(
            &mut request,
            json!({"marketPriceOracle": read(world, source.account_id)}),
        );
        request
    };
    tick(&mut world.state, T0 + 1_000);
    let quote = plan(api::redemption_rate_update_quote, keeper(&world)).expect("opaque quote");
    assert_eq!(quote.get("canSubmit"), Some(&Value::Bool(true)));
    assert_eq!(quote.get("marketPrice"), Some(&Value::Null));
    assert_eq!(
        quote.pointer("/warnings/0/code").and_then(Value::as_str),
        Some("oracle_quote_unavailable")
    );
    let strict = plan(api::update_redemption_rate_plan, keeper(&world)).expect("strict plan");
    execute(&mut world, strict, &[]);
    assert_eq!(engine(&world).redemption.last_updated_at, T0 + 1_000);

    tick(&mut world.state, T0 + 2_000);
    let refresh = plan(api::refresh_globals_plan, keeper(&world)).expect("refresh plan");
    execute(&mut world, refresh, &[]);
    let updated = engine(&world);
    assert_eq!(updated.redemption.last_updated_at, T0 + 2_000);
    assert_eq!(updated.fee.last_accrued_at, T0 + 2_000);
}

#[test]
fn reciprocal_twap_quote_matches_the_guest_update() {
    use std::num::NonZeroU128;

    use stablecoin_core::math::inverse_oracle_price_to_fixed_point;

    let mut world = world();
    initialize(&mut world);
    tick(&mut world.state, T0 + 1_000);
    let collateral = world.collateral_definition;
    let stablecoin = definition_id(&world);
    publish_price_for_pair(&mut world, ORACLE_ONE / 2, collateral, stablecoin);
    let quote = plan(api::redemption_rate_update_quote, global(&world)).expect("reciprocal quote");
    let published = NonZeroU128::new(oracle_price(&world).price).expect("nonzero published price");
    assert_eq!(
        quote.get("marketPrice"),
        Some(&json!(
            inverse_oracle_price_to_fixed_point(published).to_string()
        ))
    );
    let strict = plan(api::update_redemption_rate_plan, global(&world)).expect("strict plan");
    execute(&mut world, strict, &[]);
    let updated = engine(&world).redemption;
    assert_eq!(updated.last_updated_at, T0 + 1_000);
    assert_eq!(
        quote.get("nextRedemptionRatePerMillisecond"),
        Some(&json!(updated.redemption_rate_per_millisecond.to_string()))
    );
    assert_eq!(
        quote.get("nextControllerIntegralTerm"),
        Some(&json!(updated.controller_integral_term.to_string()))
    );
}
