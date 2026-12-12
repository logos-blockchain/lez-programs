//! The stablecoin through its real guest, against the real token program, the real TWAP oracle
//! and LEZ's clock: every conversation of the design, as whole transactions on a `V03State`.
//!
//! [`harness::send`] checks after every stablecoin transaction, successful or refused, that the
//! engine is not left waiting for a reply.

#[path = "stablecoin/harness.rs"]
mod harness;
#[path = "stablecoin/module.rs"]
mod module;

use clock_core::clock_actor;
use harness::*;
use integration_tests::{account, assert_refused, key, tick};
use lee::error::{InvalidProgramBehaviorError, LeeError};
use lee_core::{
    account::{AccountId, Actor},
    execution_state::ExecutionError,
    program::TransactionEvent,
};
use program_revert::{INSUFFICIENT_BALANCE, INVALID_INPUT};
use stablecoin_core::{
    event::{DebtRepaid, RedemptionRateUpdated, StabilityFeeAccrued},
    math::mul_div,
    Message, FIXED_POINT_ONE,
};
use token_core::TokenDefinition;

/// The surplus and stablecoin balances that move together, read at once.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
struct Stablecoin {
    surplus: u128,
    supply: u128,
}

fn stablecoin_balances(world: &World) -> Stablecoin {
    Stablecoin {
        surplus: holding_balance(world, surplus_id(world)),
        supply: total_supply(world, definition_id(world)),
    }
}

fn debt(world: &World, user: &User) -> u128 {
    position(world, user.id())
        .expect("the user has a position")
        .normalized_debt_amount
}

fn collateral(world: &World, user: &User) -> u128 {
    position(world, user.id())
        .expect("the user has a position")
        .collateral_amount
}

/// An initialized world and a user with `collateral` in a holding.
fn world_with_user(collateral: u128) -> (World, User) {
    let mut world = world();
    initialize(&mut world);
    let user = user(&mut world, 30, collateral);
    (world, user)
}

// ── Initialize ───────────────────────────────────────────────────────────────────

#[test]
fn initialize_creates_the_engine_and_the_stablecoin_token() {
    let mut world = world();
    initialize(&mut world);
    let engine = engine(&world);
    assert_eq!(engine.pending, None);
    assert_eq!(engine.fee.last_accrued_at, T0);
    assert_eq!(engine.redemption.last_updated_at, T0);
    assert_eq!(engine.parameters.token_program_id, world.token);
    assert_eq!(engine.fee.accumulated_rate_at_last_accrual, FIXED_POINT_ONE);
    assert_eq!(engine.fee.total_normalized_debt, 0);
    let parameters = &engine.parameters;
    assert_eq!(parameters.admin_account_id, account(&world.admin));
    assert_eq!(
        parameters.freeze_authority_account_id,
        account(&world.freeze_authority)
    );
    assert_eq!(parameters.stablecoin_definition_id, definition_id(&world));
    assert_eq!(
        parameters.collateral_definition_id,
        world.collateral_definition
    );
    assert_eq!(parameters.market_price_oracle_id, price_account_id(&world));
    assert_eq!(parameters.market_price_oracle_program_id, world.oracle);
    assert_eq!(parameters.minimum_debt_amount, 10);
    assert_eq!(parameters.debt_ceiling, 1_000_000_000);
    assert!(!parameters.is_frozen);
    assert_eq!(
        stablecoin_balances(&world),
        Stablecoin {
            surplus: 0,
            supply: 0
        }
    );
    // The stablecoin definition is its own mint authority, so the engine can mint through it.
    assert_eq!(
        definition(&world, definition_id(&world)),
        TokenDefinition {
            name: "Stable".to_owned(),
            total_supply: 0,
            authority: Some(definition_id(&world)),
        }
    );
    assert_eq!(
        holding(&world, surplus_id(&world)).definition_id,
        definition_id(&world)
    );
    assert_eq!(position(&world, account(&world.admin)), None);
}

#[test]
fn initialize_gives_the_program_account_an_empty_holding_and_initializes_the_surplus() {
    let mut world = world();
    initialize(&mut world);

    // The program account is the definition's initial holding, of an empty supply: a PDA cannot
    // sign, so the surplus holding cannot be the initial holding any more.
    assert_eq!(
        holding(&world, world.stablecoin),
        token_core::TokenHolding {
            definition_id: definition_id(&world),
            balance: 0,
        }
    );
    assert_eq!(
        holding(&world, surplus_id(&world)),
        token_core::TokenHolding {
            definition_id: definition_id(&world),
            balance: 0,
        }
    );
}

#[test]
fn initialize_without_the_program_accounts_holding_declared_is_refused() {
    let mut world = world();
    let root = stablecoin(&world, world.stablecoin);
    let holding = token(&world, world.stablecoin);
    let past_root: Vec<_> = initialize_actors(&world)
        .into_iter()
        .filter(|actor| *actor != holding)
        .collect();
    let message = Message::from(initialize_args(&world));
    let program_key = world.program_key.clone();

    let result = send(&mut world, root, &past_root, &[&program_key], &message);

    // The root run holds a grant only over the actors the transaction marks as signers, so it
    // cannot lend the token one over the program account's holding.
    assert!(
        matches!(
            &result,
            Err(LeeError::InvalidProgramBehavior(InvalidProgramBehaviorError::Execution(
                ExecutionError::UnheldGrant { actor }
            ))) if *actor == holding
        ),
        "expected the holding's grant to be unheld, got {result:?}"
    );
    assert_eq!(stablecoin_state(&world, engine_id(&world)), None);
    assert_eq!(token_state(&world, definition_id(&world)), None);
}

#[test]
fn initialize_signed_by_anyone_else_is_refused() {
    let mut world = world();
    let other = key(9);
    let root = stablecoin(&world, account(&other));
    let past_root = initialize_actors(&world);
    let message = Message::from(initialize_args(&world));

    let result = send(&mut world, root, &past_root, &[&other], &message);

    assert_refused(
        &result,
        INVALID_INPUT,
        "only the program's own account may initialize it",
    );
    assert_eq!(stablecoin_state(&world, engine_id(&world)), None);
}

#[test]
fn initialize_twice_is_refused() {
    let mut world = world();
    initialize(&mut world);
    let before = engine(&world);
    let definition_before = definition(&world, definition_id(&world));

    let result = try_initialize(&mut world);

    // The program account's first message is the token's `NewDefinition`, which fails at the
    // existing definition before the engine sees `InitializeEngine`.
    assert_refused(&result, INVALID_INPUT, "definition account must be empty");
    assert_eq!(engine(&world), before);
    assert_eq!(definition(&world, definition_id(&world)), definition_before);
}

// ── AccrueStabilityFee ───────────────────────────────────────────────────────────

#[test]
fn anyone_can_accrue_and_the_engine_follows_the_clock() {
    let mut world = world();
    initialize(&mut world);
    tick(&mut world.state, T0 + 60_000);
    accrue(&mut world).expect("the poke succeeds");
    let engine = engine(&world);
    assert_eq!(engine.pending, None);
    assert_eq!(engine.fee.last_accrued_at, T0 + 60_000);
    // The fee is above 1.0 per millisecond, so 60_000 ms of the clock's time compound it.
    assert!(engine.fee.accumulated_rate_at_last_accrual > FIXED_POINT_ONE);
}

#[test]
fn accrue_with_debt_mints_the_fees_to_the_surplus_holding() {
    let (mut world, user) = world_with_user(200_000_000);
    open_position(&mut world, &user, 150_000_000).expect("the position opens");
    generate(&mut world, &user, 100_000_000).expect("the debt is generated");
    let before = stablecoin_balances(&world);
    let rate_before = engine(&world).fee.accumulated_rate_at_last_accrual;
    tick(&mut world.state, T0 + 3_600_000);

    let events = accrue(&mut world).expect("the poke succeeds");

    let accrued = events_of::<StabilityFeeAccrued>(&events);
    let [StabilityFeeAccrued { accrued_fees, .. }] = accrued.as_slice() else {
        panic!("expected one accrual event, got {accrued:?}");
    };
    // An hour at about 100% a year on 100_000_000 is about 7_900.
    assert!(*accrued_fees > 7_000, "{accrued_fees}");
    assert_eq!(
        stablecoin_balances(&world),
        Stablecoin {
            surplus: before.surplus + accrued_fees,
            supply: before.supply + accrued_fees,
        }
    );
    let engine = engine(&world);
    assert!(engine.fee.accumulated_rate_at_last_accrual > rate_before);
    assert_eq!(engine.fee.last_accrued_at, T0 + 3_600_000);
    assert_eq!(engine.fee.total_normalized_debt, 100_000_000);
    assert_eq!(debt(&world, &user), 100_000_000);
}

// ── Positions ────────────────────────────────────────────────────────────────────

#[test]
fn full_position_lifecycle() {
    let (mut world, user) = world_with_user(10_000);
    let vault = vault_id(&world, user.id());

    open_position(&mut world, &user, 1_500).expect("the position opens");
    assert_eq!(collateral(&world, &user), 1_500);
    assert_eq!(debt(&world, &user), 0);
    assert_eq!(holding_balance(&world, vault), 1_500);
    assert_eq!(holding_balance(&world, user.collateral_id()), 8_500);

    generate(&mut world, &user, 1_000).expect("the debt is generated");
    // The accumulator is still 1.0: no time has passed since initialize.
    assert_eq!(debt(&world, &user), 1_000);
    assert_eq!(engine(&world).fee.total_normalized_debt, 1_000);
    assert_eq!(holding_balance(&world, user.stable_id()), 1_000);
    assert_eq!(total_supply(&world, definition_id(&world)), 1_000);

    // A second owner provides the stablecoin to top the holding up for the accrued fee. Their
    // larger debt makes the repayment's own accrual mint whole units to the surplus.
    let donor = harness::user(&mut world, 40, 20_000_000);
    open_position(&mut world, &donor, 20_000_000).expect("the donor's position opens");
    generate(&mut world, &donor, 10_000_000).expect("the donor's debt is generated");
    tick(&mut world.state, T0 + 60_000);
    transfer(&mut world, &donor.stable, user.stable_id(), 1).expect("the top-up arrives");
    let before = stablecoin_balances(&world);
    let fee_before = engine(&world).fee;

    let events = repay(&mut world, &user, 2_000).expect("the debt is repaid");

    // A minute at about 100% a year makes 1_000 of debt cost 1_000.0013: the repayment burns
    // the ceiling of that, not the 2_000 the owner authorized.
    let repaid = events_of::<DebtRepaid>(&events);
    assert_eq!(
        repaid,
        vec![DebtRepaid {
            owner: user.id(),
            amount_burned: 1_001,
            normalized_debt_delta: 1_000,
        }]
    );
    // The fees on 10_001_000 of normalized debt over the minute, from the engine's own
    // accumulator, not from the events: about 13.
    let accrued = mul_div(
        fee_before.total_normalized_debt,
        engine(&world).fee.accumulated_rate_at_last_accrual
            - fee_before.accumulated_rate_at_last_accrual,
        FIXED_POINT_ONE,
    );
    assert_eq!(accrued, 13);
    assert_eq!(holding_balance(&world, user.stable_id()), 0);
    // The repayment passes through the surplus holding and is burned there: the surplus moves
    // only by the accrued fees, the supply falls by the burn.
    assert_eq!(
        stablecoin_balances(&world),
        Stablecoin {
            surplus: before.surplus + accrued,
            supply: before.supply + accrued - 1_001,
        }
    );
    assert_eq!(debt(&world, &user), 0);
    assert_eq!(engine(&world).fee.total_normalized_debt, 10_000_000);

    withdraw(&mut world, &user, 1_500).expect("the collateral is withdrawn");
    assert_eq!(collateral(&world, &user), 0);
    assert_eq!(holding_balance(&world, vault), 0);
    assert_eq!(holding_balance(&world, user.collateral_id()), 10_000);

    close(&mut world, &user).expect("the position closes");
    assert_eq!(position(&world, user.id()), None);
}

#[test]
fn debt_limits_bound_minting_and_partial_repayment() {
    let (mut world, user) = world_with_user(5_000);
    open_position(&mut world, &user, 5_000).expect("the position opens");

    assert_refused(
        &generate(&mut world, &user, 5),
        INVALID_INPUT,
        "Position debt is below minimum_debt_amount",
    );
    assert_refused(
        &generate(&mut world, &user, 1_000_000_001),
        INVALID_INPUT,
        "Global debt ceiling exceeded",
    );

    assert_refused(
        &admin(
            &mut world,
            &Message::SetDebtLimits {
                minimum_debt_amount: 0,
                debt_ceiling: 10,
            },
        ),
        INVALID_INPUT,
        "Debt limits require 0 < minimum_debt_amount <= debt_ceiling",
    );
    admin(
        &mut world,
        &Message::SetDebtLimits {
            minimum_debt_amount: 100,
            debt_ceiling: 2_000,
        },
    )
    .expect("the admin sets the debt limits");
    let parameters = engine(&world).parameters;
    assert_eq!(parameters.minimum_debt_amount, 100);
    assert_eq!(parameters.debt_ceiling, 2_000);

    assert_refused(
        &generate(&mut world, &user, 50),
        INVALID_INPUT,
        "Position debt is below minimum_debt_amount",
    );
    assert_refused(
        &generate(&mut world, &user, 2_001),
        INVALID_INPUT,
        "Global debt ceiling exceeded",
    );
    generate(&mut world, &user, 1_000).expect("a debt within the limits is generated");
    assert_eq!(debt(&world, &user), 1_000);

    // A partial repayment may not leave the position under the floor.
    assert_refused(
        &repay(&mut world, &user, 950),
        INVALID_INPUT,
        "Position debt is below minimum_debt_amount",
    );
    assert_eq!(debt(&world, &user), 1_000);
    repay(&mut world, &user, 900).expect("a repayment leaving the floor succeeds");
    assert_eq!(debt(&world, &user), 100);
    assert_eq!(holding_balance(&world, user.stable_id()), 100);
    assert_eq!(engine(&world).fee.total_normalized_debt, 100);
}

/// The token debits and credits the same holding, so nothing would leave the vault.
#[test]
fn a_withdrawal_to_the_positions_own_vault_is_refused() {
    let (mut world, user) = world_with_user(2_000);
    let vault = vault_id(&world, user.id());
    open_position(&mut world, &user, 10).expect("the position opens");
    let past_root = [
        stablecoin(&world, engine_id(&world)),
        clock_actor(),
        token(&world, vault),
    ];

    let result = position_message(
        &mut world,
        &user,
        &past_root,
        &[],
        &Message::WithdrawCollateral {
            to: vault,
            amount: 10,
        },
    );

    // A refused transaction records no events, so no `CollateralWithdrawn` either.
    assert_refused(
        &result,
        INVALID_INPUT,
        "Collateral cannot be withdrawn to the position's own vault",
    );
    assert_eq!(
        position(&world, user.id())
            .expect("the position stays")
            .collateral_amount,
        10
    );
    assert_eq!(holding_balance(&world, vault), 10);
}

#[test]
fn a_debt_free_position_withdraws_while_frozen() {
    let (mut world, user) = world_with_user(2_000);
    let vault = vault_id(&world, user.id());
    open_position(&mut world, &user, 1_500).expect("the position opens");
    let mut accrued = 0;
    let mut count_fees = |events: &[TransactionEvent]| {
        accrued += events_of::<StabilityFeeAccrued>(events)
            .iter()
            .map(|event| event.accrued_fees)
            .sum::<u128>();
    };
    count_fees(&generate(&mut world, &user, 1_000).expect("the debt is generated"));
    count_fees(&repay(&mut world, &user, 1_000).expect("the debt is repaid"));
    tick(&mut world.state, T0 + 60_000);
    count_fees(&accrue(&mut world).expect("the poke succeeds"));
    freeze(&mut world);
    assert!(engine(&world).parameters.is_frozen);

    withdraw(&mut world, &user, 1_500).expect("a debt-free position withdraws while frozen");
    close(&mut world, &user).expect("the position closes while frozen");

    assert_eq!(holding_balance(&world, vault), 0);
    assert_eq!(holding_balance(&world, user.collateral_id()), 2_000);
    assert_eq!(position(&world, user.id()), None);
    assert_eq!(engine(&world).fee.total_normalized_debt, 0);
    assert_eq!(holding_balance(&world, surplus_id(&world)), accrued);
}

#[test]
fn deposit_then_withdraw_respects_the_ratio() {
    let (mut world, user) = world_with_user(10_000);
    let vault = vault_id(&world, user.id());
    open_position(&mut world, &user, 1_500).expect("the position opens");
    // 1_000 of debt at a redemption price of 1.0 and a ratio of 1.5 needs exactly 1_500.
    generate(&mut world, &user, 1_000).expect("the debt is generated");

    assert_refused(
        &withdraw(&mut world, &user, 1),
        INVALID_INPUT,
        "Position is undercollateralized",
    );
    assert_eq!(collateral(&world, &user), 1_500);

    deposit(&mut world, &user, 300).expect("the deposit succeeds");
    assert_eq!(collateral(&world, &user), 1_800);
    assert_eq!(holding_balance(&world, vault), 1_800);

    withdraw(&mut world, &user, 300).expect("the surplus collateral is withdrawn");
    assert_eq!(collateral(&world, &user), 1_500);
    assert_eq!(holding_balance(&world, vault), 1_500);
    assert_eq!(holding_balance(&world, user.collateral_id()), 8_500);
    assert_refused(
        &withdraw(&mut world, &user, 1),
        INVALID_INPUT,
        "Position is undercollateralized",
    );
}

#[test]
fn freeze_blocks_open_generate_and_indebted_withdraw_but_not_deposit_repay_close() {
    let (mut world, indebted) = world_with_user(10_000);
    open_position(&mut world, &indebted, 3_000).expect("the position opens");
    generate(&mut world, &indebted, 1_000).expect("the debt is generated");
    let newcomer = user(&mut world, 40, 1_000);
    let empty = user(&mut world, 50, 0);
    open_position(&mut world, &empty, 0).expect("an empty position opens");
    freeze(&mut world);

    assert_refused(
        &open_position(&mut world, &newcomer, 500),
        INVALID_INPUT,
        "Protocol is frozen",
    );
    assert_eq!(position(&world, newcomer.id()), None);
    assert_refused(
        &generate(&mut world, &indebted, 10),
        INVALID_INPUT,
        "Protocol is frozen",
    );
    assert_refused(
        &withdraw(&mut world, &indebted, 1),
        INVALID_INPUT,
        "Protocol is frozen",
    );
    assert_eq!(debt(&world, &indebted), 1_000);
    assert_eq!(collateral(&world, &indebted), 3_000);

    deposit(&mut world, &indebted, 100).expect("a deposit succeeds while frozen");
    assert_eq!(collateral(&world, &indebted), 3_100);
    repay(&mut world, &indebted, 500).expect("a repayment succeeds while frozen");
    assert_eq!(debt(&world, &indebted), 500);
    close(&mut world, &empty).expect("a close succeeds while frozen");
    assert_eq!(position(&world, empty.id()), None);

    unfreeze(&mut world);
    generate(&mut world, &indebted, 10).expect("generating resumes after unfreeze");
    assert_eq!(debt(&world, &indebted), 510);
}

#[test]
fn only_the_owner_moves_a_position() {
    let (mut world, user) = world_with_user(10_000);
    open_position(&mut world, &user, 1_500).expect("the position opens");
    let before = position(&world, user.id());
    let other = key(9);
    let root = stablecoin(&world, user.id());
    let past_root = [
        stablecoin(&world, engine_id(&world)),
        clock_actor(),
        token(&world, vault_id(&world, user.id())),
        token(&world, account(&other)),
    ];
    let message = Message::WithdrawCollateral {
        to: account(&other),
        amount: 1_500,
    };

    let signed_by_another = send(&mut world, root, &past_root, &[&other], &message);
    let unsigned = send(&mut world, root, &past_root, &[], &message);

    assert_refused(
        &signed_by_another,
        INVALID_INPUT,
        "only the account's owner may send this",
    );
    assert_refused(
        &unsigned,
        INVALID_INPUT,
        "only the account's owner may send this",
    );
    assert_eq!(position(&world, user.id()), before);
    assert_eq!(holding_balance(&world, vault_id(&world, user.id())), 1_500);
}

#[test]
fn a_donation_to_the_vault_is_ignored() {
    let (mut world, user) = world_with_user(10_000);
    let vault = vault_id(&world, user.id());
    open_position(&mut world, &user, 1_500).expect("the position opens");

    transfer(&mut world, &user.collateral, vault, 500).expect("the donation arrives");
    assert_eq!(holding_balance(&world, vault), 2_000);
    assert_eq!(collateral(&world, &user), 1_500);

    withdraw(&mut world, &user, 1_500).expect("the stored collateral is withdrawn");
    close(&mut world, &user).expect("the position closes");
    assert_eq!(position(&world, user.id()), None);
    // The donation stays in the vault, stranded.
    assert_eq!(holding_balance(&world, vault), 500);
}

#[test]
fn a_deposit_from_a_holding_of_another_token_is_refused() {
    let (mut world, user) = world_with_user(10_000);
    open_position(&mut world, &user, 1_500).expect("the position opens");
    let other_holding = key(61);
    create_token(&mut world, &key(60), "Other", 1_000, &other_holding);

    let result = deposit_from(&mut world, &user, &other_holding, 100);

    // The vault is a collateral holding, so the token refuses to credit it with another token.
    assert_refused(&result, INVALID_INPUT, "recipient holds another token");
    assert_eq!(collateral(&world, &user), 1_500);
    assert_eq!(holding_balance(&world, account(&other_holding)), 1_000);
    assert_eq!(holding_balance(&world, vault_id(&world, user.id())), 1_500);
}

/// The vault's credit is an async `IncreaseBalance`. The deposit's seeded `InitializeHolding`
/// is a sync message to the vault, so a caller who leaves the vault out of the declared actors
/// cannot get the credit, and with it the refusal of another token, deferred: the transaction
/// fails before anything is counted.
#[test]
fn a_deposit_that_leaves_the_vault_undeclared_is_refused() {
    let (mut world, user) = world_with_user(10_000);
    open_position(&mut world, &user, 1_500).expect("the position opens");
    let other_holding = key(61);
    create_token(&mut world, &key(60), "Other", 1_000, &other_holding);
    let vault = vault_id(&world, user.id());

    let past_root = [token(&world, account(&other_holding))];
    let result = position_message(
        &mut world,
        &user,
        &past_root,
        &[&other_holding],
        &Message::DepositCollateral {
            collateral_holding: account(&other_holding),
            amount: 100,
        },
    );

    assert!(
        matches!(
            &result,
            Err(LeeError::InvalidProgramBehavior(InvalidProgramBehaviorError::Execution(
                ExecutionError::UndeclaredActor { actor }
            ))) if *actor == token(&world, vault)
        ),
        "expected the vault to be undeclared, got {result:?}"
    );
    assert_eq!(collateral(&world, &user), 1_500);
    assert_eq!(holding_balance(&world, vault), 1_500);
    assert_eq!(holding_balance(&world, account(&other_holding)), 1_000);
}

// ── Debt ─────────────────────────────────────────────────────────────────────────

#[test]
fn replies_reach_only_the_requesting_position() {
    let (mut world, first) = world_with_user(10_000);
    let second = user(&mut world, 40, 10_000);
    open_position(&mut world, &first, 1_500).expect("the first position opens");
    open_position(&mut world, &second, 1_500).expect("the second position opens");
    let second_before = position(&world, second.id());

    generate(&mut world, &second, 700).expect("the second owner generates debt");

    assert_eq!(debt(&world, &second), 700);
    assert_eq!(holding_balance(&world, second.stable_id()), 700);
    assert_eq!(debt(&world, &first), 0);
    assert_eq!(holding_balance(&world, first.stable_id()), 0);
    assert_eq!(
        position(&world, second.id()).map(|p| p.collateral_amount),
        second_before.map(|p| p.collateral_amount)
    );
    assert_eq!(engine(&world).fee.total_normalized_debt, 700);

    generate(&mut world, &first, 300).expect("the first owner generates debt");
    assert_eq!(debt(&world, &first), 300);
    assert_eq!(holding_balance(&world, first.stable_id()), 300);
    assert_eq!(debt(&world, &second), 700);
    assert_eq!(holding_balance(&world, second.stable_id()), 700);
}

#[test]
fn a_zero_generate_and_a_zero_repay_change_nothing() {
    let (mut world, user) = world_with_user(10_000);
    open_position(&mut world, &user, 1_500).expect("the position opens");
    generate(&mut world, &user, 0).expect("a zero generate on a debt-free position succeeds");
    assert_eq!(debt(&world, &user), 0);
    generate(&mut world, &user, 1_000).expect("the debt is generated");
    let snapshot = |world: &World| {
        (
            position(world, user.id()),
            engine(world).fee,
            holding_balance(world, user.stable_id()),
            stablecoin_balances(world),
        )
    };
    let before = snapshot(&world);

    // The token accepts a zero mint, a zero transfer and a zero burn, so the stablecoin still
    // sends them.
    generate(&mut world, &user, 0).expect("a zero generate succeeds");
    assert_eq!(snapshot(&world), before);
    repay(&mut world, &user, 0).expect("a zero repay succeeds");
    assert_eq!(snapshot(&world), before);
}

#[test]
fn repay_with_a_holding_of_another_token_is_refused() {
    let (mut world, user) = world_with_user(10_000);
    open_position(&mut world, &user, 1_500).expect("the position opens");
    generate(&mut world, &user, 1_000).expect("the debt is generated");
    let collateral_before = holding_balance(&world, user.collateral_id());
    let stablecoin_before = stablecoin_balances(&world);

    // The owner signs for their collateral holding and names it as the stablecoin to burn.
    let result = repay_from(&mut world, &user, &user.collateral, 500);

    // The repayment is paid into the surplus holding first, a stablecoin holding, so the
    // token refuses the collateral.
    assert_refused(&result, INVALID_INPUT, "recipient holds another token");
    assert_eq!(debt(&world, &user), 1_000);
    assert_eq!(engine(&world).fee.total_normalized_debt, 1_000);
    assert_eq!(
        holding_balance(&world, user.collateral_id()),
        collateral_before
    );
    assert_eq!(
        total_supply(&world, world.collateral_definition),
        COLLATERAL_SUPPLY
    );
    assert_eq!(stablecoin_balances(&world), stablecoin_before);
}

/// The refusal when a holding the transaction did not sign for is asked to move tokens: no
/// signature covers its account, and the stablecoin attaches no seed to the token messages it
/// sends to a caller-named holding.
const UNSIGNED_HOLDING: &str = "sender holding must authorize the transfer";

/// A repayment whose holding did not sign: the position's root run attaches the grant over the
/// holding to its `SettleRepay`, and LEZ refuses a grant the sender does not hold.
fn assert_unheld_holding_grant<T: std::fmt::Debug>(
    world: &World,
    result: &Result<T, LeeError>,
    holding: AccountId,
) {
    assert!(
        matches!(
            result,
            Err(LeeError::InvalidProgramBehavior(InvalidProgramBehaviorError::Execution(
                ExecutionError::UnheldGrant { actor }
            ))) if *actor == token(world, holding)
        ),
        "expected the holding's grant to be unheld, got {result:?}"
    );
}

#[test]
fn repay_from_the_surplus_holding_is_refused() {
    let (mut world, user) = world_with_user(200_000_000);
    open_position(&mut world, &user, 150_000_000).expect("the position opens");
    generate(&mut world, &user, 100_000_000).expect("the debt is generated");
    tick(&mut world.state, T0 + 3_600_000);
    accrue(&mut world).expect("the poke succeeds");
    let before = stablecoin_balances(&world);
    assert!(before.surplus > 0, "the surplus holds the accrued fees");
    let surplus = surplus_id(&world);
    let past_root = [
        stablecoin(&world, engine_id(&world)),
        clock_actor(),
        token(&world, definition_id(&world)),
        token(&world, surplus),
    ];

    // The owner names the surplus holding as the stablecoin to repay with, and signs alone.
    let result = position_message(
        &mut world,
        &user,
        &past_root,
        &[],
        &Message::RepayDebt {
            stablecoin_holding: surplus,
            maximum_amount: 1_000,
        },
    );

    // A PDA cannot sign, so no transaction grants the surplus holding and the settlement cannot
    // carry its grant: the protocol's fees cannot be burned against the caller's debt.
    assert_unheld_holding_grant(&world, &result, surplus);
    assert_eq!(debt(&world, &user), 100_000_000);
    assert_eq!(engine(&world).fee.total_normalized_debt, 100_000_000);
    assert_eq!(stablecoin_balances(&world), before);
}

#[test]
fn repay_from_another_users_holding_is_refused() {
    let (mut world, user) = world_with_user(10_000);
    open_position(&mut world, &user, 1_500).expect("the position opens");
    generate(&mut world, &user, 1_000).expect("the debt is generated");
    let other = harness::user(&mut world, 40, 10_000);
    open_position(&mut world, &other, 1_500).expect("the other position opens");
    generate(&mut world, &other, 1_000).expect("the other debt is generated");
    let stablecoin_before = stablecoin_balances(&world);
    let past_root = [
        stablecoin(&world, engine_id(&world)),
        clock_actor(),
        token(&world, definition_id(&world)),
        token(&world, surplus_id(&world)),
        token(&world, other.stable_id()),
    ];

    let result = position_message(
        &mut world,
        &user,
        &past_root,
        &[],
        &Message::RepayDebt {
            stablecoin_holding: other.stable_id(),
            maximum_amount: 1_000,
        },
    );

    assert_unheld_holding_grant(&world, &result, other.stable_id());
    assert_eq!(debt(&world, &user), 1_000);
    assert_eq!(debt(&world, &other), 1_000);
    assert_eq!(holding_balance(&world, other.stable_id()), 1_000);
    assert_eq!(engine(&world).fee.total_normalized_debt, 2_000);
    assert_eq!(stablecoin_balances(&world), stablecoin_before);
}

/// The point of `SettleRepay`: the engine burns what the debt costs, which may be less than
/// the maximum the owner authorized, and only that leaves the holding.
#[test]
fn repay_from_a_holding_with_exactly_the_debt_succeeds_below_the_maximum() {
    let (mut world, user) = world_with_user(10_000);
    open_position(&mut world, &user, 1_500).expect("the position opens");
    generate(&mut world, &user, 1_000).expect("the debt is generated");
    assert_eq!(holding_balance(&world, user.stable_id()), 1_000);
    let before = stablecoin_balances(&world);

    // No time has passed: the debt costs exactly the 1_000 the holding holds.
    let events = repay(&mut world, &user, 5_000).expect("the debt is repaid");

    assert_eq!(
        events_of::<DebtRepaid>(&events),
        vec![DebtRepaid {
            owner: user.id(),
            amount_burned: 1_000,
            normalized_debt_delta: 1_000,
        }]
    );
    assert_eq!(holding_balance(&world, user.stable_id()), 0);
    assert_eq!(debt(&world, &user), 0);
    assert_eq!(
        position(&world, user.id()).map(|position| position.pending_burn),
        Some(None)
    );
    assert_eq!(engine(&world).fee.total_normalized_debt, 0);
    assert_eq!(
        stablecoin_balances(&world),
        Stablecoin {
            surplus: before.surplus,
            supply: before.supply - 1_000,
        }
    );
}

/// The repayment's own accrual mints the fees to the surplus holding first; the settlement then
/// moves exactly the engine's burn through the surplus holding and leaves nothing parked.
#[test]
fn a_repayment_that_accrues_fees_settles_exactly_the_burn() {
    let (mut world, user) = world_with_user(200_000_000);
    open_position(&mut world, &user, 150_000_000).expect("the position opens");
    generate(&mut world, &user, 100_000_000).expect("the debt is generated");
    tick(&mut world.state, T0 + 3_600_000);
    let before = stablecoin_balances(&world);
    let fee_before = engine(&world).fee;

    let events = repay(&mut world, &user, 40_000_000).expect("the debt is partly repaid");

    let accrued = events_of::<StabilityFeeAccrued>(&events);
    let [StabilityFeeAccrued { accrued_fees, .. }] = accrued.as_slice() else {
        panic!("one accrual, got {accrued:?}")
    };
    let fee_after = engine(&world).fee;
    // The fees on the whole normalized debt over the hour, from the engine's own accumulator.
    let expected_fees = mul_div(
        fee_before.total_normalized_debt,
        fee_after.accumulated_rate_at_last_accrual - fee_before.accumulated_rate_at_last_accrual,
        FIXED_POINT_ONE,
    );
    assert!(
        expected_fees > 0,
        "an hour at about 100% a year accrues fees"
    );
    assert_eq!(*accrued_fees, expected_fees);
    let repaid = events_of::<DebtRepaid>(&events);
    let [DebtRepaid {
        amount_burned,
        normalized_debt_delta,
        ..
    }] = repaid.as_slice()
    else {
        panic!("one repayment, got {repaid:?}")
    };
    assert_eq!(*amount_burned, 40_000_000);
    assert_eq!(debt(&world, &user), 100_000_000 - normalized_debt_delta);
    assert_eq!(
        fee_after.total_normalized_debt,
        100_000_000 - normalized_debt_delta
    );
    assert_eq!(
        position(&world, user.id()).map(|position| position.pending_burn),
        Some(None)
    );
    assert_eq!(holding_balance(&world, user.stable_id()), 60_000_000);
    assert_eq!(
        stablecoin_balances(&world),
        Stablecoin {
            surplus: before.surplus + expected_fees,
            supply: before.supply + expected_fees - 40_000_000,
        }
    );
}

#[test]
fn a_deposit_from_a_vault_is_refused() {
    let (mut world, user) = world_with_user(10_000);
    open_position(&mut world, &user, 1_500).expect("the position opens");
    let other = harness::user(&mut world, 40, 10_000);
    open_position(&mut world, &other, 1_000).expect("the other position opens");
    let own_vault = vault_id(&world, user.id());
    let other_vault = vault_id(&world, other.id());

    for vault in [own_vault, other_vault] {
        let past_root = [token(&world, vault), token(&world, own_vault)];
        let result = position_message(
            &mut world,
            &user,
            &past_root,
            &[],
            &Message::DepositCollateral {
                collateral_holding: vault,
                amount: 100,
            },
        );

        // A vault is a stablecoin PDA: it cannot sign, and a deposit carries no vault seed.
        assert_refused(&result, INVALID_INPUT, UNSIGNED_HOLDING);
        assert_eq!(collateral(&world, &user), 1_500);
        assert_eq!(collateral(&world, &other), 1_000);
        assert_eq!(holding_balance(&world, own_vault), 1_500);
        assert_eq!(holding_balance(&world, other_vault), 1_000);
    }
}

#[test]
fn open_from_an_unsigned_holding_is_refused() {
    let (mut world, user) = world_with_user(0);
    let other = harness::user(&mut world, 40, 10_000);
    let past_root = [
        stablecoin(&world, engine_id(&world)),
        token(&world, vault_id(&world, user.id())),
        token(&world, world.collateral_definition),
        token(&world, other.collateral_id()),
    ];

    // The owner names someone else's collateral holding and signs alone.
    let result = position_message(
        &mut world,
        &user,
        &past_root,
        &[],
        &Message::OpenPosition {
            collateral_holding: other.collateral_id(),
            initial_collateral_amount: 500,
        },
    );

    assert_refused(&result, INVALID_INPUT, UNSIGNED_HOLDING);
    assert_eq!(position(&world, user.id()), None);
    assert_eq!(holding_balance(&world, other.collateral_id()), 10_000);
}

#[test]
fn open_from_a_holding_of_another_token_is_refused() {
    let (mut world, user) = world_with_user(0);
    let other_holding = key(61);
    create_token(&mut world, &key(60), "Other", 1_000, &other_holding);
    let past_root = [
        stablecoin(&world, engine_id(&world)),
        token(&world, vault_id(&world, user.id())),
        token(&world, world.collateral_definition),
        token(&world, account(&other_holding)),
    ];

    let result = position_message(
        &mut world,
        &user,
        &past_root,
        &[&other_holding],
        &Message::OpenPosition {
            collateral_holding: account(&other_holding),
            initial_collateral_amount: 500,
        },
    );

    // `opened` has made the vault a collateral holding by the time `FundPosition` runs, so the
    // token refuses to credit it with another token, and the whole open fails.
    assert_refused(&result, INVALID_INPUT, "recipient holds another token");
    assert_eq!(position(&world, user.id()), None);
    assert_eq!(holding_balance(&world, account(&other_holding)), 1_000);
}

/// A holding may be the owner's own account: its token actor is separate from its stablecoin
/// actor, and the owner's one signature marks both `Signer`. The open lends `FundPosition` only
/// the token's grant, and the repayment's settlement lends the token only that grant too.
#[test]
fn open_and_repay_with_the_owners_own_account_as_the_holding() {
    let (mut world, user) = world_with_user(0);
    let collateral_definition = world.collateral_definition;
    initialize_holding(&mut world, &user.owner, collateral_definition);
    transfer(&mut world, &collateral_holder(), user.id(), 2_000).expect("the holder funds it");
    let past_root = [
        stablecoin(&world, engine_id(&world)),
        token(&world, vault_id(&world, user.id())),
        token(&world, world.collateral_definition),
        token(&world, user.id()),
    ];

    position_message(
        &mut world,
        &user,
        &past_root,
        &[],
        &Message::OpenPosition {
            collateral_holding: user.id(),
            initial_collateral_amount: 1_500,
        },
    )
    .expect("the position opens from the owner's own account");

    assert_eq!(collateral(&world, &user), 1_500);
    assert_eq!(holding_balance(&world, vault_id(&world, user.id())), 1_500);
    assert_eq!(holding_balance(&world, user.id()), 500);

    // An account holds one token state, so the stablecoin side needs another owner, whose own
    // account holds the stablecoin.
    let borrower = harness::user(&mut world, 40, 10_000);
    let stablecoin_definition = definition_id(&world);
    initialize_holding(&mut world, &borrower.owner, stablecoin_definition);
    open_position(&mut world, &borrower, 1_500).expect("the borrower's position opens");
    let to_own_account = [
        stablecoin(&world, engine_id(&world)),
        clock_actor(),
        token(&world, definition_id(&world)),
        token(&world, surplus_id(&world)),
        token(&world, borrower.id()),
    ];
    position_message(
        &mut world,
        &borrower,
        &to_own_account,
        &[],
        &Message::GenerateDebt {
            to: borrower.id(),
            amount: 1_000,
        },
    )
    .expect("the debt is minted to the owner's own account");
    assert_eq!(holding_balance(&world, borrower.id()), 1_000);

    position_message(
        &mut world,
        &borrower,
        &to_own_account,
        &[],
        &Message::RepayDebt {
            stablecoin_holding: borrower.id(),
            maximum_amount: 1_000,
        },
    )
    .expect("the debt is repaid from the owner's own account");

    assert_eq!(debt(&world, &borrower), 0);
    assert_eq!(holding_balance(&world, borrower.id()), 0);
    assert_eq!(
        position(&world, borrower.id()).map(|position| position.pending_burn),
        Some(None)
    );
}

/// The open's root run cannot tell the token's grant over the collateral holding from a
/// look-alike's, so it lends `FundPosition` every grant over that account. The transfer goes to
/// the holding at the position's own token program, so a look-alike actor under another program,
/// marked as a signer, cannot credit collateral that never arrived.
#[test]
fn open_with_a_look_alike_holding_cannot_credit_collateral() {
    let (mut world, user) = world_with_user(0);
    let look_alike = Actor::new(user.collateral_id(), SOURCE);
    let past_root = [
        stablecoin(&world, engine_id(&world)),
        token(&world, vault_id(&world, user.id())),
        token(&world, world.collateral_definition),
        look_alike,
        token(&world, user.collateral_id()),
    ];

    // The holding signs, so both its actors are signers; its token holding is empty.
    let result = position_message(
        &mut world,
        &user,
        &past_root,
        &[&user.collateral],
        &Message::OpenPosition {
            collateral_holding: user.collateral_id(),
            initial_collateral_amount: 500,
        },
    );

    assert_refused(&result, INSUFFICIENT_BALANCE, "insufficient balance");
    assert_eq!(position(&world, user.id()), None);
    assert_eq!(holding_balance(&world, user.collateral_id()), 0);
}

// ── Admin ────────────────────────────────────────────────────────────────────────

#[test]
fn admin_retunes_parameters_then_rotates_the_role() {
    let mut world = world();
    initialize(&mut world);

    admin(
        &mut world,
        &Message::SetMinimumCollateralizationRatio {
            new_ratio: FIXED_POINT_ONE * 2,
        },
    )
    .expect("the ratio changes");
    admin(
        &mut world,
        &Message::SetControllerGains {
            new_proportional_gain: 3,
            new_integral_gain: 4,
        },
    )
    .expect("the gains change");
    admin(
        &mut world,
        &Message::SetTimingParameters {
            minimum_milliseconds_between_rate_updates: 2_000,
            maximum_oracle_price_age_milliseconds: 20_000,
        },
    )
    .expect("the timings change");
    let elsewhere = AccountId::new([0xC1; 32]);
    let oracle = world.oracle;
    admin(
        &mut world,
        &Message::SetMarketPriceOracle {
            oracle_account_id: elsewhere,
            oracle_program_id: oracle,
        },
    )
    .expect("the oracle changes");
    assert_eq!(engine(&world).parameters.market_price_oracle_id, elsewhere);
    let price_account = price_account_id(&world);
    admin(
        &mut world,
        &Message::SetMarketPriceOracle {
            oracle_account_id: price_account,
            oracle_program_id: oracle,
        },
    )
    .expect("the oracle changes back");
    admin(
        &mut world,
        &Message::SetDebtLimits {
            minimum_debt_amount: 20,
            debt_ceiling: 5_000,
        },
    )
    .expect("the debt limits change");
    tick(&mut world.state, T0 + 10_000);
    admin(
        &mut world,
        &Message::SetStabilityFeePerMillisecond {
            new_rate: FIXED_POINT_ONE,
        },
    )
    .expect("the fee changes");
    tick(&mut world.state, T0 + 20_000);
    admin(&mut world, &Message::ResetRedemptionRateController).expect("the controller is reset");

    let engine_after = engine(&world);
    let parameters = &engine_after.parameters;
    assert_eq!(
        parameters.minimum_collateralization_ratio,
        FIXED_POINT_ONE * 2
    );
    assert_eq!(parameters.controller_proportional_gain, 3);
    assert_eq!(parameters.controller_integral_gain, 4);
    assert_eq!(parameters.minimum_milliseconds_between_rate_updates, 2_000);
    assert_eq!(parameters.maximum_oracle_price_age_milliseconds, 20_000);
    assert_eq!(parameters.market_price_oracle_id, price_account);
    assert_eq!(parameters.minimum_debt_amount, 20);
    assert_eq!(parameters.debt_ceiling, 5_000);
    assert_eq!(parameters.stability_fee_per_millisecond, FIXED_POINT_ONE);
    // The fee setter accrued at the old rate up to its own time.
    assert_eq!(engine_after.fee.last_accrued_at, T0 + 10_000);
    assert_eq!(engine_after.redemption.last_updated_at, T0 + 20_000);
    assert_eq!(
        engine_after.redemption.redemption_rate_per_millisecond,
        FIXED_POINT_ONE
    );
    assert_eq!(engine_after.redemption.controller_integral_term, 0);

    // The freeze authority may not retune; the admin may not freeze.
    let freeze_authority = world.freeze_authority.clone();
    assert_refused(
        &seat(
            &mut world,
            &freeze_authority,
            &Message::SetControllerGains {
                new_proportional_gain: 5,
                new_integral_gain: 5,
            },
        ),
        INVALID_INPUT,
        "Signer is not the protocol's admin",
    );
    assert_refused(
        &admin(&mut world, &Message::Freeze),
        INVALID_INPUT,
        "Signer is not the protocol's freeze authority",
    );

    let new_freeze_authority = key(71);
    admin(
        &mut world,
        &Message::SetFreezeAuthority {
            new_freeze_authority_account_id: account(&new_freeze_authority),
        },
    )
    .expect("the freeze authority rotates");
    assert_refused(
        &seat(&mut world, &freeze_authority, &Message::Freeze),
        INVALID_INPUT,
        "Signer is not the protocol's freeze authority",
    );
    seat(&mut world, &new_freeze_authority, &Message::Freeze)
        .expect("the new freeze authority freezes");
    assert!(engine(&world).parameters.is_frozen);

    let new_admin = key(70);
    admin(
        &mut world,
        &Message::SetAdmin {
            new_admin_account_id: account(&new_admin),
        },
    )
    .expect("the admin rotates");
    assert_eq!(
        engine(&world).parameters.admin_account_id,
        account(&new_admin)
    );
    let retune = Message::SetControllerGains {
        new_proportional_gain: 6,
        new_integral_gain: 7,
    };
    assert_refused(
        &admin(&mut world, &retune),
        INVALID_INPUT,
        "Signer is not the protocol's admin",
    );
    seat(&mut world, &new_admin, &retune).expect("the new admin retunes");
    assert_eq!(engine(&world).parameters.controller_proportional_gain, 6);
}

// ── The oracle ───────────────────────────────────────────────────────────────────

#[test]
fn update_redemption_rate_follows_the_oracle() {
    let mut world = world();
    initialize(&mut world);
    admin(
        &mut world,
        &Message::SetControllerGains {
            new_proportional_gain: 10_i128.pow(24),
            new_integral_gain: 0,
        },
    )
    .expect("the gains change");
    tick(&mut world.state, T0 + 2_000);
    // The market trades the stablecoin at 2.0 collateral, above its redemption price of 1.0.
    publish_price(&mut world, 2 * ORACLE_ONE);
    assert_eq!(oracle_price(&world).timestamp, T0 + 2_000);

    let events = update_redemption_rate(&mut world).expect("the update succeeds");

    let redemption = engine(&world).redemption;
    assert_eq!(redemption.last_updated_at, T0 + 2_000);
    assert!(
        redemption.redemption_rate_per_millisecond < FIXED_POINT_ONE,
        "the redemption rate falls toward the market: {redemption:?}"
    );
    assert_eq!(
        events_of::<RedemptionRateUpdated>(&events),
        vec![RedemptionRateUpdated {
            redemption_price: redemption.redemption_price_at_last_update,
            redemption_rate_per_millisecond: redemption.redemption_rate_per_millisecond,
            now: T0 + 2_000,
        }]
    );
}

#[test]
fn launches_before_the_market_price_oracle_exists() {
    let mut world = world();
    // The engine is bound to the price account's address before the account exists.
    initialize(&mut world);
    assert!(world
        .state
        .get_account_by_id(price_account_id(&world))
        .data
        .actor_state(world.oracle)
        .is_empty());
    let redemption_before = engine(&world).redemption;
    tick(&mut world.state, T0 + 2_000);

    refresh(&mut world, false).expect("a refresh without the oracle succeeds");
    assert_eq!(engine(&world).fee.last_accrued_at, T0 + 2_000);
    let result = update_redemption_rate(&mut world);
    assert_price_account_missing(&world, &result);
    let result = refresh(&mut world, true);
    assert_price_account_missing(&world, &result);
    assert_eq!(engine(&world).redemption, redemption_before);

    // The feed comes online with collateral as its base after the engine bound its address.
    let collateral = world.collateral_definition;
    let stablecoin = definition_id(&world);
    publish_price_for_pair(&mut world, ORACLE_ONE / 2, collateral, stablecoin);
    update_redemption_rate(&mut world).expect("the update succeeds");
    assert_eq!(engine(&world).redemption.last_updated_at, T0 + 2_000);
    tick(&mut world.state, T0 + 3_000);
    refresh(&mut world, true).expect("the refresh succeeds");
    let engine = engine(&world);
    assert_eq!(engine.redemption.last_updated_at, T0 + 3_000);
    assert_eq!(engine.fee.last_accrued_at, T0 + 3_000);
}

/// Panics unless `result` failed because the oracle's price account does not exist yet: LEZ
/// does not admit a message to an empty public PDA actor nobody grants the seed for, so the
/// oracle never runs and the whole transaction fails.
fn assert_price_account_missing<T: std::fmt::Debug>(world: &World, result: &Result<T, LeeError>) {
    assert!(
        matches!(
            result,
            Err(LeeError::InvalidProgramBehavior(InvalidProgramBehaviorError::Execution(
                ExecutionError::UnadmittedPublicActor { actor }
            ))) if *actor == price_actor(world)
        ),
        "expected the price actor to be unadmitted, got {result:?}"
    );
}

/// A world whose oracle published at `T0 + 2_000`, the clock just past the price's maximum age.
fn world_with_a_stale_price() -> World {
    let mut world = world();
    initialize(&mut world);
    tick(&mut world.state, T0 + 2_000);
    publish_price(&mut world, 2 * ORACLE_ONE);
    tick(&mut world.state, T0 + 2_000 + 10_001);
    world
}

#[test]
fn refresh_skips_a_stale_price() {
    let mut world = world_with_a_stale_price();
    let redemption_before = engine(&world).redemption;

    refresh(&mut world, true).expect("a refresh with a stale price succeeds");

    let engine = engine(&world);
    assert_eq!(engine.redemption, redemption_before);
    assert_eq!(engine.fee.last_accrued_at, T0 + 12_001);
}

#[test]
fn update_refuses_a_stale_price() {
    let mut world = world_with_a_stale_price();
    let redemption_before = engine(&world).redemption;

    let result = update_redemption_rate(&mut world);

    assert_refused(
        &result,
        INVALID_INPUT,
        "Market price oracle observation is stale",
    );
    assert_eq!(engine(&world).redemption, redemption_before);
}

/// An oracle whose program accepts `ReadPrice` and never replies (the price source stores what
/// another actor sends it and sends nothing back) must fail the transaction, not leave the engine
/// waiting for a reply that never comes.
#[test]
fn an_oracle_that_does_not_reply_fails_the_transaction() {
    let mut world = world();
    initialize(&mut world);
    make_silent_oracle(&mut world);
    admin(
        &mut world,
        &Message::SetMarketPriceOracle {
            oracle_account_id: source_actor().account_id,
            oracle_program_id: source_actor().program_account_id,
        },
    )
    .expect("the admin binds the silent oracle");
    tick(&mut world.state, T0 + 2_000);

    // A refused transaction is rolled back: the engine is stored exactly as before it.
    let before = engine_bytes(&world);
    let result = poke(
        &mut world,
        &[clock_actor(), source_actor()],
        &Message::UpdateRedemptionRate,
    );
    assert_refused(
        &result,
        INVALID_INPUT,
        "the market price oracle did not reply",
    );
    assert_eq!(engine_bytes(&world), before);

    let before = engine_bytes(&world);
    let mut past_root = poke_actors(&world);
    past_root.push(source_actor());
    let result = poke(
        &mut world,
        &past_root,
        &Message::RefreshGlobals {
            consult_oracle: true,
        },
    );
    assert_refused(
        &result,
        INVALID_INPUT,
        "the market price oracle did not reply",
    );
    // Not even the fee accrual the refresh did before asking the oracle is kept.
    assert_eq!(engine_bytes(&world), before);

    accrue(&mut world).expect("the engine still serves the next poke");
    assert_eq!(engine(&world).fee.last_accrued_at, T0 + 2_000);
}

// ── Every transaction leaves the engine idle ─────────────────────────────────────

/// `send` asserts this after every transaction of every test; this one walks the refusals that
/// happen while the engine is parked, at each kind of reply.
#[test]
fn the_engine_is_never_left_waiting() {
    let (mut world, user) = world_with_user(10_000);
    open_position(&mut world, &user, 1_500).expect("the position opens");

    // Refused on the clock's reply.
    assert_refused(
        &generate(&mut world, &user, 1_001),
        INVALID_INPUT,
        "Position is undercollateralized",
    );
    assert_eq!(engine(&world).pending, None);
    generate(&mut world, &user, 1_000).expect("the debt is generated");
    assert_refused(
        &withdraw(&mut world, &user, 1),
        INVALID_INPUT,
        "Position is undercollateralized",
    );
    assert_eq!(engine(&world).pending, None);
    assert_refused(
        &update_redemption_rate(&mut world),
        INVALID_INPUT,
        "update_redemption_rate called too soon since last update",
    );
    assert_eq!(engine(&world).pending, None);

    // The engine parks and asks the oracle, but LEZ rejects the delivery to the price account,
    // which does not exist yet: the oracle never runs and the whole transaction is rejected.
    tick(&mut world.state, T0 + 2_000);
    let result = update_redemption_rate(&mut world);
    assert_price_account_missing(&world, &result);
    assert_eq!(engine(&world).pending, None);

    // The engine still serves the next conversation.
    accrue(&mut world).expect("the poke succeeds");
    assert_eq!(engine(&world).fee.last_accrued_at, T0 + 2_000);
}
