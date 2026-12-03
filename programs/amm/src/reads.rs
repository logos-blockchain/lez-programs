use amm_core::{AmmState, Internal, Message, Pending, PoolDefinition, MINIMUM_LIQUIDITY};
use lee_core::{
    account::{AccountId, Actor},
    program::{ReceiveInput, Response, StateReply, SyncMessage},
};
use token_core::{TokenHolding, TokenState};

use crate::{actor, add, remove, swap, sync};

pub(crate) fn start(input: &ReceiveInput, state: Option<AmmState>, request: Message) -> Response {
    let Some(AmmState::Pool(pool)) = state else {
        panic!("receiver is not an AMM pool")
    };
    let config_id = pool.config_id;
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
    let expected = actor(input, config_id);
    let pending = Pending {
        config_id,
        config: None,
        pool,
        request,
        expected_account: expected.account_id,
        expected_program: expected.program_account_id,
        remaining: vec![],
        holdings: vec![],
    };
    // Reads execute before this sibling self-message, which keeps the user's grants
    // with the pool throughout the continuation.
    let grants = input
        .grants
        .iter()
        .copied()
        .filter(|actor| debits.contains(&Some(actor.account_id)));
    let response = Response::set_state(AmmState::Pending(Box::new(pending)).encode())
        .send_sync(expected, &Internal::ReadState)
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

fn state_reply(input: &ReceiveInput, pending: &Pending) -> StateReply {
    assert_eq!(
        input.from,
        Some(Actor::new(
            pending.expected_account,
            pending.expected_program
        )),
        "unexpected AMM state reply sender"
    );
    borsh::from_slice(&input.message).expect("state reply must decode")
}

pub(crate) fn reply(input: &ReceiveInput, mut pending: Pending) -> Response {
    let reply = state_reply(input, &pending);
    if pending.config.is_none() {
        let Some(AmmState::Config(config)) = AmmState::decode(&reply.state) else {
            panic!("AMM config must be initialized")
        };
        pending.config = Some(config);
        let pool = &pending.pool;
        let mut accounts = match &pending.request {
            // A credit to an undeclared public recipient can be deferred. Touch each
            // deposit vault synchronously before relying on its incoming credit.
            Message::AddLiquidity { .. } | Message::SyncReserves => {
                vec![pool.vault_a_id, pool.vault_b_id]
            }
            Message::SwapExactInput { token_in, .. }
            | Message::SwapExactOutput { token_in, .. } => {
                vec![if *token_in == pool.definition_token_a_id {
                    pool.vault_a_id
                } else {
                    assert_eq!(
                        *token_in, pool.definition_token_b_id,
                        "input token is not part of the pool"
                    );
                    pool.vault_b_id
                }]
            }
            Message::RemoveLiquidity {
                user_holding_lp, ..
            } => vec![*user_holding_lp],
            Message::CreatePriceAccounts { .. } => Vec::new(),
            Message::Initialize { .. }
            | Message::UpdateConfig { .. }
            | Message::NewDefinition { .. }
            | Message::WithdrawProtocolFees { .. }
            | Message::ReadState => unreachable!("pool operation"),
        };
        accounts.reverse();
        pending.remaining = accounts;
        return next(pending);
    }
    let holding = match TokenState::decode(&reply.state) {
        Some(TokenState::Holding(holding)) => Some(holding),
        None => None,
        Some(TokenState::Definition(_)) => panic!("expected a token holding"),
    };
    pending.holdings.push(holding);
    next(pending)
}

pub(crate) fn lp_supply_reply(input: &ReceiveInput, mut pending: Pending) -> Response {
    let reply = state_reply(input, &pending);
    let Some(TokenState::Definition(definition)) = TokenState::decode(&reply.state) else {
        panic!("LP token definition must be initialized")
    };
    pending.pool.liquidity_pool_supply = definition.total_supply;
    Response::set_state(AmmState::Ready(Box::new(pending)).encode())
}

fn next(mut pending: Pending) -> Response {
    if let Some(account) = pending.remaining.pop() {
        let token = pending
            .config
            .as_ref()
            .expect("config was read")
            .token_program_id;
        let expected = Actor::new(account, token);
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
        let token = pending
            .config
            .as_ref()
            .expect("config was read")
            .token_program_id;
        let expected = Actor::new(pool.liquidity_pool_id, token);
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
    assert!(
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
        .expect("token holding must be initialized");
    assert_eq!(
        holding.definition_id, definition,
        "holding has the wrong token definition"
    );
    holding
}

pub(crate) fn pool(pending: &Pending) -> PoolDefinition {
    pending.pool.clone()
}
