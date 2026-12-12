//! `OpenPosition`: a position is the stablecoin program's actor state on the owner's own
//! account. Opening asks the engine for approval (the protocol must not be frozen; the engine
//! also names the token program and the collateral), then initializes the vault's token holding
//! and pulls the initial collateral in.
//!
//! The conversation, all in the owner's transaction, depth first:
//!
//! 1. The position, at the owner's signed root message, sends the engine `OpenRequest`, then, when
//!    the amount is non-zero, itself `FundPosition` with every grant it holds over the collateral
//!    holding's account. It cannot address the transfer yet: the token program arrives with the
//!    engine's approval.
//! 2. The engine approves with `OpenApproved`; the position writes itself and sends the vault's
//!    seeded `InitializeHolding`.
//! 3. `FundPosition` runs after that whole subtree: the position transfers the amount from the
//!    holding at its own token program into the vault, lending the grant over that actor only. A
//!    grant over a look-alike actor under another program is never attached to anything.

use lee_core::{
    account::{AccountId, Actor},
    program::{ReceiveInput, Response, SyncMessage},
};
use program_revert::{require, revert, INVALID_INPUT};
use stablecoin_core::{
    compute_position_vault_pda, compute_position_vault_pda_seed,
    event::{PositionOpened, StablecoinEvent as _},
    Internal, Position, StablecoinState,
};

use crate::{checks, engine_actor, engine_state, position_state, program_id, save_position};

/// At the owner's actor, signed as a root message: ask the engine to approve a new position,
/// then fund it with `initial_collateral_amount` from `collateral_holding` in a later run (no
/// funding when it is zero).
///
/// The funding carries every grant this run holds over `collateral_holding`'s account under
/// another program than this one; this run holds the token's when the transaction marks the
/// holding as a signer.
///
/// # Failures
/// - `"this actor is the engine"` when the receiver holds engine state.
/// - `"this account already has a position"` when it holds a position.
/// - `"only the account's owner may send this"` when the message is nested or unsigned.
pub(crate) fn open_position(
    input: &ReceiveInput,
    collateral_holding: AccountId,
    initial_collateral_amount: u128,
) -> Response {
    assert_no_state(input);
    checks::assert_owner(input);
    let response = Response::keep_state().send_sync(
        engine_actor(input),
        &Internal::OpenRequest {
            initial_collateral_amount,
        },
    );
    if initial_collateral_amount == 0 {
        return response;
    }
    // Never this program's own grants: when the holding is the owner's own account, the grant
    // over the position itself stays behind.
    let holding_grants = input.grants.iter().copied().filter(|grant| {
        grant.account_id == collateral_holding
            && grant.program_account_id != input.receiver.program_account_id
    });
    response.send(
        SyncMessage::new(
            input.receiver,
            &Internal::FundPosition {
                collateral_holding,
                amount: initial_collateral_amount,
            },
        )
        .with_grants(holding_grants),
    )
}

/// At the engine, from the position's actor: approve unless the protocol is frozen, replying
/// to the sender with the token program and the collateral definition. Any actor of this
/// program may ask: only the program's own code, after its owner check, sends `OpenRequest`.
///
/// # Failures
/// - `"this actor is not the engine"` when the receiver holds no engine state.
/// - `"Protocol is frozen"` while the protocol is frozen.
pub(crate) fn approve(
    input: &ReceiveInput,
    from: Actor,
    initial_collateral_amount: u128,
) -> Response {
    let parameters = engine_state(input).parameters;
    require!(INVALID_INPUT, !parameters.is_frozen, "Protocol is frozen");
    Response::keep_state().send_sync(
        from,
        &Internal::OpenApproved {
            token_program_id: parameters.token_program_id,
            collateral_definition_id: parameters.collateral_definition_id,
            initial_collateral_amount,
        },
    )
}

/// At the owner's actor, from the engine: write the position with `initial_collateral_amount`
/// and initialize the vault's token holding. The collateral itself arrives with `FundPosition`
/// right after, in the same transaction.
///
/// The seeded `InitializeHolding` is a sync message to `vault@token`, so the transaction must
/// declare the vault, and the funding transfer's async credit to it is delivered in the same
/// transaction, where a holding of another token is refused. A deposit relies on the same pin
/// (see `deposit_collateral`).
///
/// # Failures
/// - `"this actor is the engine"` / `"this account already has a position"` when the receiver holds
///   state.
/// - `"only the engine may send this"` when the sender is anyone else.
pub(crate) fn opened(
    input: &ReceiveInput,
    token_program_id: AccountId,
    collateral_definition_id: AccountId,
    initial_collateral_amount: u128,
) -> Response {
    assert_no_state(input);
    checks::assert_from_engine(input);
    let owner = input.receiver.account_id;
    let vault = compute_position_vault_pda(program_id(input), owner);
    save_position(Position {
        token_program_id,
        collateral_definition_id,
        collateral_amount: initial_collateral_amount,
        normalized_debt_amount: 0,
        pending_burn: None,
    })
    .send(
        SyncMessage::new(
            Actor::new(vault, token_program_id),
            &token_core::Message::InitializeHolding {
                definition: collateral_definition_id,
            },
        )
        .with_pda_seeds([compute_position_vault_pda_seed(owner)]),
    )
    .event(
        PositionOpened {
            owner,
            vault,
            collateral_amount: initial_collateral_amount,
        }
        .to_program_event(),
    )
}

/// At the owner's actor, from itself: pull `amount` from `collateral_holding` at the position's
/// token program into the vault, lending the grant over that actor if the root run lent it.
///
/// # Failures
/// - `"only the position itself may send this"` when the sender is any other actor.
/// - `"this account has no position"` when the receiver holds no position.
pub(crate) fn fund(input: &ReceiveInput, collateral_holding: AccountId, amount: u128) -> Response {
    require!(
        INVALID_INPUT,
        input.from == Some(input.receiver),
        "only the position itself may send this"
    );
    let position = position_state(input);
    let vault = compute_position_vault_pda(program_id(input), input.receiver.account_id);
    Response::keep_state().send(
        SyncMessage::new(
            Actor::new(collateral_holding, position.token_program_id),
            &token_core::Message::Transfer { to: vault, amount },
        )
        .with_lent_grant(input),
    )
}

/// The receiver has no position yet.
fn assert_no_state(input: &ReceiveInput) {
    match StablecoinState::decode(&input.pre_state) {
        Some(StablecoinState::Engine(_)) => revert!(INVALID_INPUT, "this actor is the engine"),
        Some(StablecoinState::Position(_)) => {
            revert!(INVALID_INPUT, "this account already has a position")
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use stablecoin_core::Internal;

    use super::*;
    use crate::test_utils::*;

    fn engine_state_at_rest() -> StablecoinState {
        StablecoinState::Engine(engine_at(1_000))
    }

    fn position_state_at_rest() -> StablecoinState {
        StablecoinState::Position(Position {
            token_program_id: TOKEN,
            collateral_definition_id: COLLATERAL_DEFINITION,
            collateral_amount: 1,
            normalized_debt_amount: 0,
            pending_burn: None,
        })
    }

    fn open(from: Option<Actor>, is_authorized: bool, pre: Option<&StablecoinState>) -> Response {
        run(
            stablecoin(OWNER),
            from,
            is_authorized,
            pre,
            &Message::OpenPosition {
                collateral_holding: HOLDING,
                initial_collateral_amount: 500,
            },
        )
    }

    fn request(engine_state: &Engine) -> Response {
        run(
            engine(),
            Some(stablecoin(OWNER)),
            false,
            Some(&StablecoinState::Engine(engine_state.clone())),
            &Internal::OpenRequest {
                initial_collateral_amount: 500,
            },
        )
    }

    fn approved(
        initial_collateral_amount: u128,
        from: Actor,
        pre: Option<&StablecoinState>,
    ) -> Response {
        run(
            stablecoin(OWNER),
            Some(from),
            false,
            pre,
            &Internal::OpenApproved {
                token_program_id: TOKEN,
                collateral_definition_id: COLLATERAL_DEFINITION,
                initial_collateral_amount,
            },
        )
    }

    fn initialize_vault() -> SyncMessage {
        SyncMessage::new(
            token(vault_id(OWNER)),
            &token_core::Message::InitializeHolding {
                definition: COLLATERAL_DEFINITION,
            },
        )
        .with_pda_seeds([compute_position_vault_pda_seed(OWNER)])
    }

    fn opened_position(collateral_amount: u128) -> Response {
        Response::set_state(
            StablecoinState::Position(Position {
                token_program_id: TOKEN,
                collateral_definition_id: COLLATERAL_DEFINITION,
                collateral_amount,
                normalized_debt_amount: 0,
                pending_burn: None,
            })
            .encode(),
        )
    }

    fn opened_event(collateral_amount: u128) -> lee_core::program::ProgramEvent {
        PositionOpened {
            owner: OWNER,
            vault: vault_id(OWNER),
            collateral_amount,
        }
        .to_program_event()
    }

    fn open_request(initial_collateral_amount: u128) -> Internal {
        Internal::OpenRequest {
            initial_collateral_amount,
        }
    }

    fn open_granted(grants: &[Actor], initial_collateral_amount: u128) -> Response {
        run_granted(
            stablecoin(OWNER),
            None,
            grants,
            None,
            &Message::OpenPosition {
                collateral_holding: HOLDING,
                initial_collateral_amount,
            },
        )
    }

    /// The owner and the collateral holding signed: the root run asks the engine, then funds
    /// the position in a later run of its own, lending it the holding's grant.
    #[test]
    fn the_owner_asks_the_engine_for_approval_then_funds_the_position() {
        assert_eq!(
            open_granted(&[stablecoin(OWNER), token(HOLDING)], 500),
            Response::keep_state()
                .send_sync(engine(), &open_request(500))
                .send(
                    SyncMessage::new(
                        stablecoin(OWNER),
                        &Internal::FundPosition {
                            collateral_holding: HOLDING,
                            amount: 500,
                        },
                    )
                    .with_grants([token(HOLDING)])
                )
        );
    }

    #[test]
    fn opening_with_no_collateral_only_asks_the_engine() {
        assert_eq!(
            open_granted(&[stablecoin(OWNER), token(HOLDING)], 0),
            Response::keep_state().send_sync(engine(), &open_request(0))
        );
    }

    /// Every grant over the holding's account under another program goes along: the root run
    /// cannot tell which is the token's. Grants over other accounts stay behind.
    #[test]
    fn the_owner_lends_every_grant_over_the_holdings_account_and_nothing_else() {
        let response = open_granted(
            &[
                stablecoin(OWNER),
                token(HOLDING),
                outsider(HOLDING),
                token(RECIPIENT),
            ],
            500,
        );
        let [_request, fund] = &response.sync_messages[..] else {
            panic!("the request and the funding")
        };
        assert_eq!(fund.grants, [token(HOLDING), outsider(HOLDING)].into());
    }

    /// The collateral holding is the owner's own account: its one signature grants both actors,
    /// and only the token's goes along, never the grant over the position itself.
    #[test]
    fn with_the_owners_own_account_as_the_holding_only_the_tokens_grant_goes_along() {
        let response = run_granted(
            stablecoin(OWNER),
            None,
            &[stablecoin(OWNER), token(OWNER)],
            None,
            &Message::OpenPosition {
                collateral_holding: OWNER,
                initial_collateral_amount: 500,
            },
        );
        assert_eq!(
            response,
            Response::keep_state()
                .send_sync(engine(), &open_request(500))
                .send(
                    SyncMessage::new(
                        stablecoin(OWNER),
                        &Internal::FundPosition {
                            collateral_holding: OWNER,
                            amount: 500,
                        },
                    )
                    .with_grants([token(OWNER)])
                )
        );
    }

    /// The token then refuses the transfer ("sender holding must authorize the transfer").
    #[test]
    fn the_owner_lends_nothing_when_the_holding_did_not_sign() {
        let response = open(None, true, None);
        let [_request, fund] = &response.sync_messages[..] else {
            panic!("the request and the funding")
        };
        assert!(fund.grants.is_empty());
    }

    #[test]
    #[should_panic(expected = "this account already has a position")]
    fn opening_over_an_existing_position_panics() {
        let _ = open(None, true, Some(&position_state_at_rest()));
    }

    #[test]
    #[should_panic(expected = "this actor is the engine")]
    fn opening_at_the_engine_panics() {
        let _ = open(None, true, Some(&engine_state_at_rest()));
    }

    #[test]
    #[should_panic(expected = "only the account's owner may send this")]
    fn opening_from_another_actor_panics() {
        let _ = open(Some(outsider(OTHER_PROGRAM)), true, None);
    }

    #[test]
    #[should_panic(expected = "only the account's owner may send this")]
    fn opening_without_the_owners_signature_panics() {
        let _ = open(None, false, None);
    }

    #[test]
    fn the_engine_approves_and_names_the_token_program_and_collateral() {
        assert_eq!(
            request(&engine_at(1_000)),
            Response::keep_state().send_sync(
                stablecoin(OWNER),
                &Internal::OpenApproved {
                    token_program_id: TOKEN,
                    collateral_definition_id: COLLATERAL_DEFINITION,
                    initial_collateral_amount: 500,
                },
            )
        );
    }

    #[test]
    #[should_panic(expected = "Protocol is frozen")]
    fn the_engine_refuses_while_frozen() {
        let mut frozen = engine_at(1_000);
        frozen.parameters.is_frozen = true;
        let _ = request(&frozen);
    }

    /// The funding transfer comes from `FundPosition`, after this run.
    #[test]
    fn the_position_opens_and_initializes_the_vault() {
        assert_eq!(
            approved(500, engine(), None),
            opened_position(500)
                .send(initialize_vault())
                .event(opened_event(500))
        );
    }

    #[test]
    fn the_position_stores_the_collateral_definition_the_engine_names() {
        let response = approved(500, engine(), None);
        let state = response.post_state.expect("the position is written");
        match StablecoinState::decode(&state) {
            Some(StablecoinState::Position(position)) => {
                assert_eq!(position.collateral_definition_id, COLLATERAL_DEFINITION);
            }
            other => panic!("expected a position, got {other:?}"),
        }
    }

    #[test]
    fn opening_with_no_collateral_only_initializes_the_vault() {
        assert_eq!(
            approved(0, engine(), None),
            opened_position(0)
                .send(initialize_vault())
                .event(opened_event(0))
        );
    }

    #[test]
    #[should_panic(expected = "only the engine may send this")]
    fn approval_from_another_stablecoin_actor_panics() {
        let _ = approved(500, stablecoin(ADMIN), None);
    }

    #[test]
    #[should_panic(expected = "this account already has a position")]
    fn approval_over_an_existing_position_panics() {
        let _ = approved(500, engine(), Some(&position_state_at_rest()));
    }

    // --- position, fund ---

    fn fund(from: Actor, grants: &[Actor], pre: Option<&StablecoinState>) -> Response {
        run_granted(
            stablecoin(OWNER),
            Some(from),
            grants,
            pre,
            &Internal::FundPosition {
                collateral_holding: HOLDING,
                amount: 500,
            },
        )
    }

    fn pull_in() -> SyncMessage {
        SyncMessage::new(
            token(HOLDING),
            &token_core::Message::Transfer {
                to: vault_id(OWNER),
                amount: 500,
            },
        )
    }

    #[test]
    fn the_position_pulls_the_collateral_in_under_the_lent_grant() {
        assert_eq!(
            fund(
                stablecoin(OWNER),
                &[token(HOLDING)],
                Some(&position_state_at_rest())
            ),
            Response::keep_state().send(pull_in().with_grants([token(HOLDING)]))
        );
    }

    /// A grant over a look-alike actor under another program reaches the funding run but never
    /// the transfer, which goes to the position's own token program.
    #[test]
    fn a_grant_over_a_look_alike_holding_never_reaches_the_transfer() {
        let response = fund(
            stablecoin(OWNER),
            &[token(HOLDING), outsider(HOLDING)],
            Some(&position_state_at_rest()),
        );
        assert_eq!(
            response.sync_messages,
            vec![pull_in().with_grants([token(HOLDING)])]
        );
    }

    /// Only the look-alike signed: the transfer to the real holding carries no grant, and the
    /// token refuses it.
    #[test]
    fn with_only_a_look_alike_grant_the_transfer_carries_none() {
        let response = fund(
            stablecoin(OWNER),
            &[outsider(HOLDING)],
            Some(&position_state_at_rest()),
        );
        assert_eq!(response.sync_messages, vec![pull_in()]);
    }

    #[test]
    #[should_panic(expected = "only the position itself may send this")]
    fn funding_from_the_engine_panics() {
        let _ = fund(engine(), &[token(HOLDING)], Some(&position_state_at_rest()));
    }

    #[test]
    #[should_panic(expected = "only the position itself may send this")]
    fn funding_from_another_position_panics() {
        let _ = fund(
            stablecoin(ADMIN),
            &[token(HOLDING)],
            Some(&position_state_at_rest()),
        );
    }

    #[test]
    #[should_panic(expected = "this account has no position")]
    fn funding_without_a_position_panics() {
        let _ = fund(stablecoin(OWNER), &[token(HOLDING)], None);
    }
}
