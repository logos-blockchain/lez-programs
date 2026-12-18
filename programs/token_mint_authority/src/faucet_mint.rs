//! One grant, from the signed recipient through its allowance and destination holding.

use lee_core::{
    account::{AccountId, Actor},
    program::{ReceiveInput, Response, StateReply, SyncMessage},
};
use program_revert::{require, require_eq, revert, UnwrapOrRevert as _, ARITHMETIC, INVALID_INPUT};
use token_core::{Message as TokenMessage, TokenState};
use token_mint_authority_core::{
    compute_mint_allowance_pda_seed, compute_mint_authority_pda_seed, FaucetState, Internal,
    FAUCET_MINT_AMOUNT, MINT_COOLDOWN_MS,
};

pub(crate) fn request(
    input: &ReceiveInput,
    token_program_id: AccountId,
    definition: AccountId,
    to: AccountId,
) -> Response {
    require!(
        INVALID_INPUT,
        input.is_authorized(),
        "recipient must authorize faucet mint"
    );
    let faucet = input.receiver.program_account_id;
    require!(
        INVALID_INPUT,
        token_program_id != faucet && token_program_id != clock_core::clock_account_id(),
        "token program must be distinct from the faucet and clock"
    );
    let seed =
        compute_mint_allowance_pda_seed(token_program_id, input.receiver.account_id, definition);
    let allowance = Actor::new(AccountId::for_public_pda(&faucet, &seed), faucet);
    // The allowance grant ends with the clock read. The token program receives only the
    // mint authority grant specific to its deployment, further down the second call. The
    // destination gets the grant over its holding when the transaction carries one, so its
    // owner can open it.
    let holding = Actor::new(to, token_program_id);
    let lent = input.grants.get(&holding).copied();
    Response::keep_state()
        .send(SyncMessage::new(allowance, &Internal::Claim).with_pda_seeds([seed]))
        .send(
            SyncMessage::new(
                Actor::new(to, faucet),
                &Internal::Fund {
                    token_program_id,
                    definition,
                    to,
                },
            )
            .with_grants(lent),
        )
}

pub(crate) fn read_clock() -> Response {
    Response::keep_state().send_sync(
        clock_core::clock_actor(),
        &clock_core::Message::ReadTimestamp { granularity: 1 },
    )
}

pub(crate) fn claim(input: &ReceiveInput, state: Option<FaucetState>) -> Response {
    let clock_core::Reply::Timestamp(now) = clock_core::Reply::from_message(&input.message) else {
        panic!("faucet requires a clock timestamp");
    };
    if let Some(previous) = idle_timestamp(state) {
        require!(
            INVALID_INPUT,
            now.saturating_sub(previous) >= MINT_COOLDOWN_MS,
            "FaucetMint cooldown has not elapsed"
        );
    }
    Response::set_state(FaucetState::Allowance { last_mint_ms: now }.encode())
}

// Actor roles can coincide: for example, a token holding can live at an allowance PDA.
// Restore the allowance's timestamp when the transient balance checks finish.
fn idle_timestamp(state: Option<FaucetState>) -> Option<u64> {
    match state {
        None => None,
        Some(FaucetState::Allowance { last_mint_ms }) => Some(last_mint_ms),
        Some(FaucetState::ReadingHolding { .. } | FaucetState::VerifyingCredit { .. }) => {
            revert!(INVALID_INPUT, "faucet mint already in progress")
        }
    }
}

pub(crate) fn fund(
    input: &ReceiveInput,
    state: Option<FaucetState>,
    token_program_id: AccountId,
    definition: AccountId,
    to: AccountId,
) -> Response {
    let holding = Actor::new(input.receiver.account_id, token_program_id);
    let pending = FaucetState::ReadingHolding {
        token_program_id,
        definition,
        to,
        last_mint_ms: idle_timestamp(state),
    };
    let mut response = Response::set_state(pending.encode());
    if input.grants.contains(&holding) {
        // Idempotent for a holding of this definition. Only its owner may open a fresh one.
        response = response.send(
            SyncMessage::new(holding, &TokenMessage::InitializeHolding { definition })
                .with_lent_grant(input),
        );
    }
    response
        .send_sync(holding, &TokenMessage::ReadState)
        .send_sync(input.receiver, &Internal::AssertSettled)
}

fn holding_balance(
    input: &ReceiveInput,
    token_program_id: AccountId,
    definition: AccountId,
) -> u128 {
    let holding_actor = Actor::new(input.receiver.account_id, token_program_id);
    require_eq!(
        INVALID_INPUT,
        input.from,
        Some(holding_actor),
        "unexpected holding state sender"
    );
    let reply: StateReply = borsh::from_slice(&input.message)
        .unwrap_or_revert(INVALID_INPUT, "holding state reply must decode");
    let Ok(TokenState::Holding(holding)) = borsh::from_slice::<TokenState>(&reply.state) else {
        revert!(
            INVALID_INPUT,
            "destination must be an initialized token holding"
        );
    };
    require_eq!(
        INVALID_INPUT,
        holding.definition_id,
        definition,
        "destination holds another token"
    );
    holding.balance
}

pub(crate) fn mint(
    input: &ReceiveInput,
    token_program_id: AccountId,
    definition: AccountId,
    to: AccountId,
    last_mint_ms: Option<u64>,
) -> Response {
    let expected_balance = holding_balance(input, token_program_id, definition)
        .checked_add(FAUCET_MINT_AMOUNT)
        .unwrap_or_revert(ARITHMETIC, "destination balance overflow");
    let seed = compute_mint_authority_pda_seed(token_program_id);
    let authority = AccountId::for_public_pda(&input.receiver.program_account_id, &seed);
    // Preserve the address supplied by the claimant when the holding is private.
    let message = TokenMessage::Mint {
        definition,
        to,
        amount: FAUCET_MINT_AMOUNT,
    };
    Response::set_state(
        FaucetState::VerifyingCredit {
            token_program_id,
            definition,
            expected_balance,
            last_mint_ms,
        }
        .encode(),
    )
    .send(
        SyncMessage::new(Actor::new(authority, token_program_id), &message).with_pda_seeds([seed]),
    )
    .send_sync(
        Actor::new(input.receiver.account_id, token_program_id),
        &TokenMessage::ReadState,
    )
}

pub(crate) fn verify(
    input: &ReceiveInput,
    token_program_id: AccountId,
    definition: AccountId,
    expected_balance: u128,
    last_mint_ms: Option<u64>,
) -> Response {
    require_eq!(
        INVALID_INPUT,
        holding_balance(input, token_program_id, definition),
        expected_balance,
        "faucet credit did not settle"
    );
    Response::set_state(last_mint_ms.map_or_else(Vec::new, |last_mint_ms| {
        FaucetState::Allowance { last_mint_ms }.encode()
    }))
}
