use lee_core::account::AccountId;
use serde_json::{json, Map, Value};
use twap_oracle_core::{
    CurrentTickState, OraclePrice, OracleState, PriceObservations, PriceSource,
    PRICE_FRACTIONAL_BITS,
};

use super::{
    request::{FeedAddressesRequest, FeedStateRequest},
    Feed, OracleApiError, OracleResult,
};
use crate::account::account_id_hex;

/// The feed's current-tick account, and with a window its observations and price accounts.
/// Derived only: says nothing about what is on chain.
pub fn feed_addresses(request: FeedAddressesRequest) -> OracleResult {
    let feed = Feed::parse(
        &request.oracle_program_id,
        &request.price_source_id,
        request.price_source_program_id.as_deref(),
        request.window_duration_ms.as_deref(),
    )?;
    Ok(Value::Object(addresses(&feed)))
}

/// The feed's addresses, and what is on each: an object, or `null` for an account without
/// oracle state. A current-tick, observations or price address that holds another kind of
/// oracle state is `invalid_account_data`.
pub fn feed_state(request: FeedStateRequest) -> OracleResult {
    let feed = Feed::parse(
        &request.oracle_program_id,
        &request.price_source_id,
        request.price_source_program_id.as_deref(),
        request.window_duration_ms.as_deref(),
    )?;
    let mut value = addresses(&feed);
    let current_tick = feed.current_tick();
    value.insert(
        "currentTick".to_owned(),
        match feed.state(&request.current_tick, current_tick)? {
            None => Value::Null,
            Some(OracleState::CurrentTick(state)) => current_tick_json(current_tick, &state),
            Some(_) => return Err(OracleApiError::new("invalid_account_data")),
        },
    );
    if let Some((observations, price)) = feed.window_accounts() {
        let (Some(observations_read), Some(price_read)) = (&request.observations, &request.price)
        else {
            return Err(OracleApiError::new("bad_request"));
        };
        value.insert(
            "observations".to_owned(),
            match feed.state(observations_read, observations)? {
                None => Value::Null,
                Some(OracleState::PriceObservations(state)) => {
                    observations_json(observations, &state)
                }
                Some(_) => return Err(OracleApiError::new("invalid_account_data")),
            },
        );
        value.insert(
            "price".to_owned(),
            match feed.state(price_read, price)? {
                None => Value::Null,
                Some(OracleState::Price(state)) => price_json(price, &state),
                Some(_) => return Err(OracleApiError::new("invalid_account_data")),
            },
        );
    } else if request.observations.is_some() || request.price.is_some() {
        return Err(OracleApiError::new("bad_request"));
    }
    Ok(Value::Object(value))
}

fn addresses(feed: &Feed) -> Map<String, Value> {
    let mut value = Map::new();
    insert_id(&mut value, "currentTickAccountId", feed.current_tick());
    if let Some((observations, price)) = feed.window_accounts() {
        insert_id(&mut value, "priceObservationsId", observations);
        insert_id(&mut value, "priceAccountId", price);
    }
    value
}

/// `key` in base58 and `{key}Hex` in lowercase hex.
pub(super) fn insert_id(value: &mut Map<String, Value>, key: &str, id: AccountId) {
    value.insert(key.to_owned(), json!(id.to_string()));
    value.insert(format!("{key}Hex"), json!(account_id_hex(id)));
}

fn with_ids(ids: &[(&str, AccountId)], rest: Value) -> Value {
    let mut value = Map::new();
    for (key, id) in ids {
        insert_id(&mut value, key, *id);
    }
    if let Value::Object(rest) = rest {
        value.extend(rest);
    }
    Value::Object(value)
}

fn source_json(source: &PriceSource) -> Value {
    match source.program_actor() {
        None => with_ids(
            &[("accountId", source.account_id())],
            json!({ "kind": "key" }),
        ),
        Some(actor) => with_ids(
            &[
                ("accountId", actor.account_id),
                ("programId", actor.program_account_id),
            ],
            json!({ "kind": "program" }),
        ),
    }
}

fn current_tick_json(account_id: AccountId, state: &CurrentTickState) -> Value {
    with_ids(
        &[("accountId", account_id)],
        json!({
            "source": source_json(&state.source),
            "tick": state.tick.to_string(),
            // 0 until the first update.
            "lastUpdatedMs": state.last_updated.to_string(),
        }),
    )
}

fn observations_json(account_id: AccountId, state: &PriceObservations) -> Value {
    // The slot before `write_index`, wrapping.
    let newest = (state.total_entries > 0)
        .then(|| {
            usize::try_from(state.write_index)
                .ok()
                .and_then(|index| index.checked_sub(1))
                .or_else(|| state.entries.len().checked_sub(1))
        })
        .flatten()
        .and_then(|index| state.entries.get(index));
    with_ids(
        &[("accountId", account_id)],
        json!({
            "windowDurationMs": state.window_duration.to_string(),
            "totalEntries": state.total_entries.to_string(),
            "lastRecordedTick": state.last_recorded_tick.to_string(),
            "newestTimestampMs": newest.map(|entry| entry.timestamp.to_string()),
            "newestTickCumulative": newest.map(|entry| entry.tick_cumulative.to_string()),
        }),
    )
}

fn price_json(account_id: AccountId, state: &OraclePrice) -> Value {
    with_ids(
        &[
            ("accountId", account_id),
            ("baseAssetId", state.base_asset),
            ("quoteAssetId", state.quote_asset),
            ("sourceId", state.source_id),
        ],
        json!({
            "price": state.price.to_string(),
            "priceFractionalBits": PRICE_FRACTIONAL_BITS,
            "timestampMs": state.timestamp.to_string(),
            "confidenceInterval": state.confidence_interval.to_string(),
        }),
    )
}
