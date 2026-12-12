use amm_core::{AmmState, Internal, Message, Pending, PoolDefinition, MINIMUM_LIQUIDITY};
use lee_core::{
    account::{AccountId, Actor},
    program::{ReceiveInput, Response, StateReply, SyncMessage},
};
use program_revert::{require, require_eq, revert, UnwrapOrRevert as _, INVALID_INPUT};
use token_core::{TokenHolding, TokenState};

use crate::{add, remove, swap, sync};

pub(crate) fn start(input: &ReceiveInput, state: Option<AmmState>, request: Message) -> Response {
    let Some(AmmState::Pool(pool)) = state else {
        revert!(INVALID_INPUT, "receiver is not an AMM pool")
    };
    let (debits, deadline) = match &request {
        Message::AddLiquidity {
            user_holding_a,
            user_holding_b,
            deadline,
            ..
        } => ([Some(*user_holding_a), Some(*user_holding_b)], *deadline),
        Message::RemoveLiquidity {
            user_holding_lp,
            deadline,
            ..
        } => ([Some(*user_holding_lp), None], *deadline),
        Message::SwapExactInput {
            user_input_holding,
            deadline,
            ..
        }
        | Message::SwapExactOutput {
            user_input_holding,
            deadline,
            ..
        } => ([Some(*user_input_holding), None], *deadline),
        Message::SyncReserves | Message::CreatePriceAccounts { .. } => ([None, None], u64::MAX),
        Message::Initialize { .. }
        | Message::UpdateConfig { .. }
        | Message::NewDefinition { .. }
        | Message::WithdrawProtocolFees { .. }
        | Message::ReadState => unreachable!("pool operation"),
    };
    // Credits to the vaults need no read: a transaction that doesn't declare a vault fails,
    // since only a private account can receive a deferred credit.
    let mut accounts = match &request {
        // Token Burn burns the holding's own definition. Check it belongs to this pool.
        Message::RemoveLiquidity {
            user_holding_lp, ..
        } => vec![*user_holding_lp],
        Message::SyncReserves => vec![pool.vault_a_id, pool.vault_b_id],
        Message::AddLiquidity { .. }
        | Message::SwapExactInput { .. }
        | Message::SwapExactOutput { .. }
        | Message::CreatePriceAccounts { .. } => Vec::new(),
        Message::Initialize { .. }
        | Message::UpdateConfig { .. }
        | Message::NewDefinition { .. }
        | Message::WithdrawProtocolFees { .. }
        | Message::ReadState => unreachable!("pool operation"),
    };
    accounts.reverse();
    let reads_lp_supply = matches!(
        request,
        Message::AddLiquidity { .. } | Message::RemoveLiquidity { .. }
    );
    let pending = Pending {
        pool: *pool,
        request,
        expected_account: input.receiver.account_id,
        expected_program: input.receiver.program_account_id,
        remaining: accounts,
        holdings: vec![],
    };
    // Nothing to read: run now, holding the user's grants.
    if pending.remaining.is_empty() && !reads_lp_supply {
        return with_deadline(execute(input, &pending), deadline);
    }
    // Reads execute before this sibling self-message, which keeps the user's grants
    // with the pool throughout the continuation.
    let grants = input
        .grants
        .iter()
        .copied()
        .filter(|actor| debits.contains(&Some(actor.account_id)));
    let response = next(pending)
        .send(SyncMessage::new(input.receiver, &Internal::Execute).with_grants(grants));
    with_deadline(response, deadline)
}

pub(crate) fn with_deadline(response: Response, deadline: u64) -> Response {
    // The former clock check accepted timestamp == deadline. An unbounded upper end
    // represents u64::MAX without overflowing its exclusive endpoint.
    match deadline.checked_add(1) {
        Some(end) => response.timestamp_window(..end),
        None => response,
    }
}

fn token_state_reply(input: &ReceiveInput, pending: &Pending) -> Option<TokenState> {
    require_eq!(
        INVALID_INPUT,
        input.from,
        Some(Actor::new(
            pending.expected_account,
            pending.expected_program
        )),
        "unexpected AMM state reply sender"
    );
    let reply: StateReply = borsh::from_slice(&input.message)
        .unwrap_or_revert(INVALID_INPUT, "state reply must decode");
    if reply.state.is_empty() {
        return None;
    }
    Some(
        borsh::from_slice(&reply.state)
            .unwrap_or_revert(INVALID_INPUT, "token actor state must decode"),
    )
}

pub(crate) fn reply(input: &ReceiveInput, mut pending: Pending) -> Response {
    let holding = match token_state_reply(input, &pending) {
        Some(TokenState::Holding(holding)) => Some(holding),
        None => None,
        Some(TokenState::Definition(_)) => revert!(INVALID_INPUT, "expected a token holding"),
    };
    pending.holdings.push(holding);
    next(pending)
}

pub(crate) fn lp_supply_reply(input: &ReceiveInput, mut pending: Pending) -> Response {
    let Some(TokenState::Definition(definition)) = token_state_reply(input, &pending) else {
        revert!(INVALID_INPUT, "LP token definition must be initialized")
    };
    pending.pool.liquidity_pool_supply = definition.total_supply;
    Response::set_state(AmmState::Ready(Box::new(pending)).encode())
}

fn next(mut pending: Pending) -> Response {
    if let Some(account) = pending.remaining.pop() {
        let expected = Actor::new(account, pending.pool.token_program_id);
        pending.expected_account = expected.account_id;
        pending.expected_program = expected.program_account_id;
        return Response::set_state(AmmState::Pending(Box::new(pending)).encode())
            .send_sync(expected, &token_core::Message::ReadState);
    }
    if matches!(
        pending.request,
        Message::AddLiquidity { .. } | Message::RemoveLiquidity { .. }
    ) {
        let pool = &pending.pool;
        let expected = Actor::new(pool.liquidity_pool_id, pool.token_program_id);
        pending.expected_account = expected.account_id;
        pending.expected_program = expected.program_account_id;
        // LP holders may burn directly through token. Read its authoritative supply
        // without granting the mint-authority seed to this read-only operation.
        return Response::set_state(AmmState::ReadingLpSupply(Box::new(pending)).encode())
            .send_sync(expected, &token_core::Message::ReadState);
    }
    Response::set_state(AmmState::Ready(Box::new(pending)).encode())
}

pub(crate) fn execute(input: &ReceiveInput, pending: &Pending) -> Response {
    require!(
        INVALID_INPUT,
        pending.pool.liquidity_pool_supply >= MINIMUM_LIQUIDITY,
        "pool liquidity is below minimum"
    );
    match pending.request {
        Message::AddLiquidity { .. } => add::execute(input, pending),
        Message::RemoveLiquidity { .. } => remove::execute(input, pending),
        Message::SwapExactInput { .. } | Message::SwapExactOutput { .. } => {
            swap::execute(input, pending)
        }
        Message::SyncReserves | Message::CreatePriceAccounts { .. } => {
            sync::execute(input, pending)
        }
        Message::Initialize { .. }
        | Message::UpdateConfig { .. }
        | Message::NewDefinition { .. }
        | Message::WithdrawProtocolFees { .. }
        | Message::ReadState => {
            unreachable!("operation continuation")
        }
    }
}

pub(crate) fn holding(snapshot: &Option<TokenHolding>, definition: AccountId) -> &TokenHolding {
    let holding = snapshot
        .as_ref()
        .unwrap_or_revert(INVALID_INPUT, "token holding must be initialized");
    require_eq!(
        INVALID_INPUT,
        holding.definition_id,
        definition,
        "holding has the wrong token definition"
    );
    holding
}

pub(crate) fn pool(pending: &Pending) -> PoolDefinition {
    pending.pool.clone()
}
