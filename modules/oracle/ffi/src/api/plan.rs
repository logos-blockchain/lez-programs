//! Transaction plans, one per oracle message a wallet can send.
//!
//! A wallet signs only for its own keys, so the source's own messages (`CreateCurrentTickAccount`,
//! `CreatePriceAccounts`, `UpdateCurrentTick`) are planned for a key source only: a program
//! source sends those from its own program. `RecordTick` and `PublishPrice` are root messages
//! anyone sends, to either kind of source's current-tick actor.
//!
//! Each plan checks the accounts it needs against the reads it is given, so the module answers
//! with an error code instead of a transaction the program refuses.

use clock_core::clock_actor;
use lee_core::account::{AccountId, Actor};
use risc0_binfmt::ProgramBinary;
use serde_json::{json, Map};
use twap_oracle_core::{Message, OracleState};

use super::{
    decode::insert_id,
    numeric::parse_u128,
    parse_account_id,
    request::{
        CreateCurrentTickAccountPlanRequest, CreatePriceAccountsPlanRequest, ProgramIdRequest,
        PublishPricePlanRequest, RecordTickPlanRequest, UpdateCurrentTickPlanRequest,
    },
    Feed, OracleApiError, OracleResult,
};
use crate::account::account_id_hex;

/// Computes a binary's ImageID.
///
/// This is **not** the program's address: a program is addressed by the `ProgramHeader`
/// account it was deployed to. Use this to check that a binary matches a header's
/// `image_id`, not to work out where the program lives.
pub fn program_id(request: ProgramIdRequest) -> OracleResult {
    let invalid = || OracleApiError::new("invalid_program_binary");
    let elf = hex::decode(&request.elf).map_err(|_| invalid())?;
    let binary = ProgramBinary::decode(&elf).map_err(|_| invalid())?;
    let image_id: lee_core::program::ProgramId =
        binary.compute_image_id().map_err(|_| invalid())?.into();
    // The words little-endian, as the header stores `image_id`.
    let mut bytes = [0_u8; 32];
    for (chunk, word) in bytes.chunks_exact_mut(4).zip(image_id) {
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    Ok(json!({ "imageId": hex::encode(bytes) }))
}

/// Root to the key's own account, which it signs; creates its current-tick actor.
pub fn create_current_tick_account_plan(
    request: CreateCurrentTickAccountPlanRequest,
) -> OracleResult {
    let feed = Feed::parse(
        &request.oracle_program_id,
        &request.price_source_id,
        None,
        None,
    )?;
    let initial_price = parse_u128(&request.initial_price)?;
    let current_tick = feed.current_tick();
    if feed.state(&request.current_tick, current_tick)?.is_some() {
        return Err(OracleApiError::new("already_initialized"));
    }
    let mut plan = Plan::new(feed.actor(current_tick), true);
    plan.message(&feed, &Message::CreateCurrentTickAccount { initial_price })
}

/// Root to the key's current-tick actor, which it signs; reads the clock, then creates the
/// window's observations and price actors.
pub fn create_price_accounts_plan(request: CreatePriceAccountsPlanRequest) -> OracleResult {
    let feed = Feed::parse(
        &request.oracle_program_id,
        &request.price_source_id,
        None,
        Some(&request.window_duration_ms),
    )?;
    let (window_duration, observations, price) = feed.require_window()?;
    let base_asset = parse_account_id(&request.base_asset_id, "invalid_account_id")?;
    let quote_asset = parse_account_id(&request.quote_asset_id, "invalid_account_id")?;
    let current_tick = require_current_tick(&feed, &request.current_tick)?;
    if feed.state(&request.observations, observations)?.is_some()
        || feed.state(&request.price, price)?.is_some()
    {
        return Err(OracleApiError::new("already_initialized"));
    }
    let mut plan = Plan::new(feed.actor(current_tick), true);
    plan.add(clock_actor());
    plan.add(feed.actor(observations));
    plan.add(feed.actor(price));
    plan.message(
        &feed,
        &Message::CreatePriceAccounts {
            window_duration,
            base_asset,
            quote_asset,
        },
    )
}

/// Root to the key's current-tick actor, which it signs; reads the clock, then sets the tick.
pub fn update_current_tick_plan(request: UpdateCurrentTickPlanRequest) -> OracleResult {
    let feed = Feed::parse(
        &request.oracle_program_id,
        &request.price_source_id,
        None,
        None,
    )?;
    let price = parse_u128(&request.price)?;
    let current_tick = require_current_tick(&feed, &request.current_tick)?;
    let mut plan = Plan::new(feed.actor(current_tick), true);
    plan.add(clock_actor());
    plan.message(&feed, &Message::UpdateCurrentTick { price })
}

/// Root to the current-tick actor, unsigned; reads the clock, then samples into the window.
pub fn record_tick_plan(request: RecordTickPlanRequest) -> OracleResult {
    let feed = Feed::parse(
        &request.oracle_program_id,
        &request.price_source_id,
        request.price_source_program_id.as_deref(),
        Some(&request.window_duration_ms),
    )?;
    let (window_duration, observations, _) = feed.require_window()?;
    let current_tick = require_current_tick(&feed, &request.current_tick)?;
    require_observations(
        &feed,
        &request.observations,
        observations,
        current_tick,
        window_duration,
    )?;
    let mut plan = Plan::new(feed.actor(current_tick), false);
    plan.add(clock_actor());
    plan.add(feed.actor(observations));
    plan.message(&feed, &Message::RecordTick { window_duration })
}

/// Root to the current-tick actor, unsigned; reads the clock, then publishes the window's TWAP.
pub fn publish_price_plan(request: PublishPricePlanRequest) -> OracleResult {
    let feed = Feed::parse(
        &request.oracle_program_id,
        &request.price_source_id,
        request.price_source_program_id.as_deref(),
        Some(&request.window_duration_ms),
    )?;
    let (window_duration, observations, price) = feed.require_window()?;
    let current_tick = require_current_tick(&feed, &request.current_tick)?;
    require_observations(
        &feed,
        &request.observations,
        observations,
        current_tick,
        window_duration,
    )?;
    match feed.state(&request.price, price)? {
        Some(OracleState::Price(_)) => {}
        None => return Err(OracleApiError::new("account_not_initialized")),
        Some(_) => return Err(OracleApiError::new("invalid_account_data")),
    }
    let mut plan = Plan::new(feed.actor(current_tick), false);
    plan.add(clock_actor());
    plan.add(feed.actor(observations));
    plan.add(feed.actor(price));
    plan.message(&feed, &Message::PublishPrice { window_duration })
}

/// The feed's current-tick actor, which must exist and belong to this feed's source.
fn require_current_tick(
    feed: &Feed,
    read: &crate::account::AccountRead,
) -> Result<AccountId, OracleApiError> {
    let current_tick = feed.current_tick();
    match feed.state(read, current_tick)? {
        Some(OracleState::CurrentTick(state)) if state.source == feed.source => Ok(current_tick),
        // Another source's current tick on this account.
        Some(OracleState::CurrentTick(_)) => Err(OracleApiError::new("price_source_mismatch")),
        None => Err(OracleApiError::new("account_not_initialized")),
        Some(_) => Err(OracleApiError::new("invalid_account_data")),
    }
}

/// The window's observations actor, which must exist and record this feed's window.
fn require_observations(
    feed: &Feed,
    read: &crate::account::AccountRead,
    observations: AccountId,
    current_tick: AccountId,
    window_duration: u64,
) -> Result<(), OracleApiError> {
    match feed.state(read, observations)? {
        Some(OracleState::PriceObservations(state))
            if state.current_tick == current_tick && state.window_duration == window_duration =>
        {
            Ok(())
        }
        None => Err(OracleApiError::new("account_not_initialized")),
        Some(_) => Err(OracleApiError::new("invalid_account_data")),
    }
}

/// The actors a transaction names: the root first, then those its sync chain reaches.
struct Plan {
    mentions: Vec<(Actor, bool)>,
}

impl Plan {
    fn new(root: Actor, signs: bool) -> Self {
        Self {
            mentions: vec![(root, signs)],
        }
    }

    fn add(&mut self, actor: Actor) {
        self.mentions.push((actor, false));
    }

    /// The transaction for `lez_core`'s `send_generic_public_transaction`, with the feed's
    /// addresses. `message` is the Borsh-encoded `twap_oracle_core::Message`, as an array of
    /// bytes.
    fn message(&mut self, feed: &Feed, message: &Message) -> OracleResult {
        for (index, (actor, _)) in self.mentions.iter().enumerate() {
            if self
                .mentions
                .iter()
                .take(index)
                .any(|(other, _)| other.account_id == actor.account_id)
            {
                return Err(OracleApiError::new("duplicate_account_id"));
            }
        }
        let message = borsh::to_vec(message).map_err(|_| OracleApiError::new("backend_error"))?;
        let mut addresses = Map::new();
        insert_id(&mut addresses, "currentTickAccountId", feed.current_tick());
        if let Some((observations, price)) = feed.window_accounts() {
            insert_id(&mut addresses, "priceObservationsId", observations);
            insert_id(&mut addresses, "priceAccountId", price);
        }
        Ok(json!({
            "plan": {
                "programId": account_id_hex(feed.program),
                "accountIds": self.ids(|actor| actor.account_id),
                "rootMention": 0,
                "signingRequirements": self.mentions.iter().map(|(_, signs)| *signs).collect::<Vec<_>>(),
                "actorPrograms": self.ids(|actor| actor.program_account_id),
                "message": message,
            },
            "addresses": addresses,
        }))
    }

    fn ids(&self, field: impl Fn(&Actor) -> AccountId) -> Vec<String> {
        self.mentions
            .iter()
            .map(|(actor, _)| account_id_hex(field(actor)))
            .collect()
    }
}
