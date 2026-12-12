//! The TWAP oracle on LEZ's actor interface.
//!
//! A handler sees one actor: a current-tick actor, an observations actor, a price actor, or an
//! empty one. Recording and publishing are sync chains from the current-tick actor to the
//! observations actor (and on to the price actor) that carry the tick forward. The current-tick
//! actor reads the clock first, parking the operation in its state until the reply arrives.
//!
//! Trust rests on the sender:
//!
//! - the clock's reply is accepted only from `clock_actor()`;
//! - [`Internal`] messages only from oracle actors, and each receiver checks that the sender is its
//!   own current-tick or observations actor;
//! - source messages only from the [`PriceSource`] stored at creation.

use lee_core::{
    account::{AccountId, Actor},
    program::{ProgramEvent, ReceiveInput, Response},
};
use program_revert::{require, revert, UnwrapOrRevert as _, INVALID_INPUT};
pub use twap_oracle_core as core;
use twap_oracle_core::{
    compute_price_observations_pda,
    event::{OracleEvent as _, Reanchored},
    CurrentTickState, Internal, Message, ObservationEntry, OraclePrice, OracleState,
    PriceObservations, PriceSource, ReadPrice, OBSERVATIONS_CAPACITY,
};

mod clock;
mod create_current_tick_account;
mod create_price_accounts;
mod publish_price;
mod read_price;
mod record_tick;
#[cfg(test)]
mod test_utils;
mod update_current_tick;

/// The guest entry point. Each kind of sender has one format: the clock's reply, [`Internal`]
/// from oracle actors, then [`ReadPrice`] or a [`Message`] from anyone else.
pub fn handle_message(input: &ReceiveInput) -> Response {
    if input.from == Some(clock_core::clock_actor()) {
        return clock::on_reply(input);
    }
    if input.from_own_program() {
        let from = input.from.expect("an internal message always has a sender");
        let message: Internal =
            borsh::from_slice(&input.message).expect("internal oracle message must decode");
        return match message {
            Internal::InitObservations {
                window_duration,
                price_source_id,
                tick,
                now,
            } => create_price_accounts::init_observations(
                input,
                from,
                window_duration,
                price_source_id,
                tick,
                now,
            ),
            Internal::InitPrice {
                window_duration,
                price_source_id,
                base_asset,
                quote_asset,
                price,
                now,
            } => create_price_accounts::init_price(
                input,
                from,
                create_price_accounts::InitPrice {
                    window_duration,
                    price_source_id,
                    base_asset,
                    quote_asset,
                    price,
                    now,
                },
            ),
            Internal::SampleTick { tick, now } => record_tick::sample_tick(input, from, tick, now),
            Internal::ComputePrice {
                tick,
                last_updated,
                now,
            } => publish_price::compute_price(input, from, tick, last_updated, now),
            Internal::SetPrice {
                current_tick,
                window_duration,
                price,
                now,
            } => publish_price::set_price(input, from, current_tick, window_duration, price, now),
        };
    }
    if ReadPrice::matches(&input.message) {
        return read_price::read_price(input);
    }
    let message: Message = borsh::from_slice(&input.message)
        .unwrap_or_revert(INVALID_INPUT, "oracle message must decode");
    match message {
        Message::CreateCurrentTickAccount { initial_price } => {
            create_current_tick_account::create_current_tick_account(input, initial_price)
        }
        Message::UpdateCurrentTick { price } => {
            update_current_tick::update_current_tick(input, price)
        }
        Message::CreatePriceAccounts {
            window_duration,
            base_asset,
            quote_asset,
        } => create_price_accounts::create_price_accounts(
            input,
            window_duration,
            base_asset,
            quote_asset,
        ),
        Message::RecordTick { window_duration } => record_tick::record_tick(input, window_duration),
        Message::PublishPrice { window_duration } => {
            publish_price::publish_price(input, window_duration)
        }
    }
}

/// The oracle's actor on `account_id`.
fn oracle_actor(input: &ReceiveInput, account_id: AccountId) -> Actor {
    Actor::new(account_id, input.receiver.program_account_id)
}

/// From the current-tick actor: its observations actor for `window_duration`.
fn observations_actor(input: &ReceiveInput, window_duration: u64) -> Actor {
    oracle_actor(
        input,
        compute_price_observations_pda(
            input.receiver.program_account_id,
            input.receiver.account_id,
            window_duration,
        ),
    )
}

fn write(state: OracleState) -> Response {
    Response::set_state(state.encode())
}

fn current_tick_state(input: &ReceiveInput) -> CurrentTickState {
    match OracleState::decode(&input.pre_state) {
        Some(OracleState::CurrentTick(state)) => state,
        Some(OracleState::PriceObservations(_) | OracleState::Price(_)) | None => {
            revert!(INVALID_INPUT, "receiver is not a current-tick actor")
        }
    }
}

fn observations_state(input: &ReceiveInput) -> PriceObservations {
    match OracleState::decode(&input.pre_state) {
        Some(OracleState::PriceObservations(state)) => state,
        Some(OracleState::CurrentTick(_) | OracleState::Price(_)) | None => {
            revert!(INVALID_INPUT, "receiver is not an observations actor")
        }
    }
}

fn price_state(input: &ReceiveInput) -> OraclePrice {
    match OracleState::decode(&input.pre_state) {
        Some(OracleState::Price(state)) => state,
        Some(OracleState::CurrentTick(_) | OracleState::PriceObservations(_)) | None => {
            revert!(INVALID_INPUT, "receiver is not a price actor")
        }
    }
}

/// A program source must send from its actor. A key source must sign a root message to its own
/// account. A key's signature reaching a nested call doesn't count.
fn assert_source(input: &ReceiveInput, source: &PriceSource) {
    match source.program_actor() {
        Some(actor) => require!(
            INVALID_INPUT,
            input.from == Some(actor),
            "sender is not the price source"
        ),
        None => require!(
            INVALID_INPUT,
            input.from.is_none()
                && input.is_authorized()
                && input.receiver.account_id == source.account_id(),
            "the price source must sign the transaction's root message"
        ),
    }
}

/// `RecordTick` and `PublishPrice` run only as the transaction's root message.
fn assert_root(input: &ReceiveInput, operation: &str) {
    require!(
        INVALID_INPUT,
        input.from.is_none(),
        "{operation} must be the transaction's root message"
    );
}

/// The minimum time between two observations. Floored to 1 so a degenerate window can't let
/// same-timestamp writes through.
fn min_interval(window_duration: u64) -> u64 {
    window_duration
        .checked_div(u64::from(OBSERVATIONS_CAPACITY))
        .expect("OBSERVATIONS_CAPACITY is non-zero")
        .max(1)
}

fn capacity() -> usize {
    usize::try_from(OBSERVATIONS_CAPACITY).expect("OBSERVATIONS_CAPACITY fits in usize")
}

/// The index of the newest entry, the one before `write_index`.
fn newest_index(observations: &PriceObservations) -> usize {
    let write_index = usize::try_from(observations.write_index).expect("write_index fits in usize");
    write_index
        .checked_sub(1)
        .unwrap_or_else(|| capacity().checked_sub(1).expect("capacity is non-zero"))
}

/// The index of the oldest entry: slot 0 until the buffer fills, then the slot about to be
/// overwritten.
fn oldest_index(observations: &PriceObservations) -> usize {
    if observations.total_entries >= u64::from(OBSERVATIONS_CAPACITY) {
        usize::try_from(observations.write_index).expect("write_index fits in usize")
    } else {
        0
    }
}

/// What [`drop_future_entries`] dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Dropped {
    /// The entries dropped.
    pub(crate) dropped: u64,
    /// The entries left, counting the restart entry if every entry was dropped.
    pub(crate) kept: u64,
}

/// Drops the entries dated after `now` and returns the counts, or `None` if none were.
///
/// A clock behind the newest entry means one of the two is wrong, and the oracle can't tell
/// which. Refusing would freeze the feed for as long as the clock stays behind, forever after a
/// far-future block, so the buffer re-anchors at the clock. The kept entries are compacted
/// oldest-first from slot 0, so the buffer reads as partial. With two or more kept, the tick
/// between the last two becomes `last_recorded_tick` again: the dropped entries' tick may be
/// from a later source change. If every entry is dated after `now`, the buffer restarts with one
/// entry at `now`, and `last_recorded_tick` is kept.
fn drop_future_entries(observations: &mut PriceObservations, now: u64) -> Option<Dropped> {
    let newest = observations
        .entries
        .get(newest_index(observations))
        .expect("newest index is within bounds");
    if newest.timestamp <= now {
        return None;
    }

    let stored = usize::try_from(observations.total_entries)
        .unwrap_or(usize::MAX)
        .min(capacity());
    let oldest = oldest_index(observations);
    observations.entries.rotate_left(oldest);
    // Stored timestamps strictly increase, so the entries dated after `now` are a suffix.
    let kept = observations
        .entries
        .iter()
        .take(stored)
        .take_while(|entry| entry.timestamp <= now)
        .count();
    for entry in observations.entries.iter_mut().skip(kept) {
        *entry = ObservationEntry::default();
    }
    if let Some([previous, last]) = kept
        .checked_sub(2)
        .and_then(|first| observations.entries.get(first..kept))
    {
        observations.last_recorded_tick = recorded_tick(previous, last);
    }
    let dropped = stored.checked_sub(kept).expect("kept <= stored");
    let kept = if kept == 0 {
        *observations
            .entries
            .first_mut()
            .expect("capacity is non-zero") = ObservationEntry {
            timestamp: now,
            tick_cumulative: 0,
        };
        1
    } else {
        kept
    };
    // At least one entry was dropped, so `kept < capacity` and the write index doesn't wrap.
    observations.write_index = u32::try_from(kept).expect("kept fits in u32");
    observations.total_entries = u64::try_from(kept).expect("kept fits in u64");
    Some(Dropped {
        dropped: u64::try_from(dropped).expect("dropped fits in u64"),
        kept: observations.total_entries,
    })
}

/// The tick recorded between two consecutive entries. `append` integrates it with checked
/// arithmetic, so the division is exact.
fn recorded_tick(previous: &ObservationEntry, last: &ObservationEntry) -> i32 {
    let elapsed_ms = last
        .timestamp
        .checked_sub(previous.timestamp)
        .and_then(|elapsed| i64::try_from(elapsed).ok())
        .expect("stored timestamps strictly increase");
    let tick = last
        .tick_cumulative
        .checked_sub(previous.tick_cumulative)
        .and_then(|difference| difference.checked_div(elapsed_ms))
        .expect("elapsed_ms is positive");
    i32::try_from(tick).expect("a recorded tick fits in i32")
}

/// The event for entries dropped by [`drop_future_entries`].
fn reanchored(
    input: &ReceiveInput,
    window_duration: u64,
    now: u64,
    Dropped { dropped, kept }: Dropped,
) -> ProgramEvent {
    Reanchored {
        price_observations: input.receiver.account_id,
        window_duration,
        timestamp: now,
        dropped,
        kept,
    }
    .to_program_event()
}
