use clock_core::clock_actor;
use lee_core::account::{AccountId, Actor};
use serde_json::{json, Value};
use twap_oracle_core::{
    compute_oracle_price_account_pda, compute_price_observations_pda, CurrentTickState, Message,
    ObservationEntry, OraclePrice, OracleState, PriceObservations, PriceSource,
    OBSERVATIONS_CAPACITY,
};

use super::*;
use crate::account::{account_id_hex, account_read, AccountRead};

const ORACLE: AccountId = AccountId::new([1; 32]);
const KEY: AccountId = AccountId::new([2; 32]);
const POOL: AccountId = AccountId::new([3; 32]);
const AMM: AccountId = AccountId::new([4; 32]);
const BASE: AccountId = AccountId::new([5; 32]);
const QUOTE: AccountId = AccountId::new([6; 32]);
const OTHER_PROGRAM: AccountId = AccountId::new([7; 32]);
const WINDOW: u64 = 2_048_000;
const ONE: u128 = 1 << 64;

fn hex(id: AccountId) -> String {
    account_id_hex(id)
}

fn pool_source() -> PriceSource {
    PriceSource::program(Actor::new(POOL, AMM))
}

fn observations_of(current_tick: AccountId) -> AccountId {
    compute_price_observations_pda(ORACLE, current_tick, WINDOW)
}

fn price_of(current_tick: AccountId) -> AccountId {
    compute_oracle_price_account_pda(ORACLE, current_tick, WINDOW)
}

/// What `lez_core` returns nothing for.
fn unknown(id: AccountId) -> AccountRead {
    AccountRead {
        id: hex(id),
        status: String::from("not_found"),
        account: None,
    }
}

/// An account the sequencer knows, with no oracle state.
fn empty(id: AccountId) -> AccountRead {
    account_read(id, &[])
}

fn with(id: AccountId, state: &OracleState) -> AccountRead {
    account_read(id, &[(ORACLE, &state.encode())])
}

fn current_tick(source: PriceSource) -> AccountRead {
    with(
        source.current_tick_account_id(),
        &OracleState::CurrentTick(CurrentTickState {
            source,
            tick: -5,
            last_updated: 7_000,
            pending: None,
        }),
    )
}

fn observations(current_tick: AccountId, total_entries: u64) -> AccountRead {
    observations_at(
        observations_of(current_tick),
        current_tick,
        WINDOW,
        total_entries,
    )
}

/// Observations stored at `id`, recording `current_tick`'s `window_duration` window.
fn observations_at(
    id: AccountId,
    current_tick: AccountId,
    window_duration: u64,
    total_entries: u64,
) -> AccountRead {
    let mut entries =
        vec![ObservationEntry::default(); usize::try_from(OBSERVATIONS_CAPACITY).expect("fits")];
    entries[0] = ObservationEntry {
        timestamp: 1_000,
        tick_cumulative: 0,
    };
    entries[1] = ObservationEntry {
        timestamp: 2_000,
        tick_cumulative: -5_000,
    };
    with(
        id,
        &OracleState::PriceObservations(PriceObservations {
            price_source_id: KEY,
            current_tick,
            window_duration,
            write_index: 2,
            total_entries,
            last_recorded_tick: -5,
            entries,
        }),
    )
}

fn price(current_tick: AccountId) -> AccountRead {
    with(
        price_of(current_tick),
        &OracleState::Price(OraclePrice {
            base_asset: BASE,
            quote_asset: QUOTE,
            price: ONE,
            timestamp: 2_000,
            source_id: KEY,
            confidence_interval: 0,
        }),
    )
}

fn error(result: OracleResult) -> &'static str {
    result.expect_err("the operation fails").code()
}

/// The plan's mentions as `(account, program, signs)`, and its message.
fn mentions(result: OracleResult) -> (Vec<(AccountId, AccountId, bool)>, Message) {
    let value = result.expect("the plan builds");
    let plan = &value["plan"];
    assert_eq!(plan["programId"], json!(hex(ORACLE)));
    assert_eq!(plan["rootMention"], json!(0));
    let ids = |key: &str| -> Vec<AccountId> {
        plan[key]
            .as_array()
            .expect("an id array")
            .iter()
            .map(|id| {
                crate::account::account_id_from_hex(id.as_str().expect("a string")).expect("an id")
            })
            .collect()
    };
    let signs: Vec<bool> =
        serde_json::from_value(plan["signingRequirements"].clone()).expect("flags");
    let bytes: Vec<u8> = serde_json::from_value(plan["message"].clone()).expect("bytes");
    let mentions = ids("accountIds")
        .into_iter()
        .zip(ids("actorPrograms"))
        .zip(signs)
        .map(|((account, program), signs)| (account, program, signs))
        .collect();
    (
        mentions,
        borsh::from_slice(&bytes).expect("an oracle message"),
    )
}

fn clock() -> (AccountId, AccountId, bool) {
    let clock = clock_actor();
    (clock.account_id, clock.program_account_id, false)
}

// ── Addresses and decoding ──────────────────────────────────────────────────────

fn addresses(source_program: Option<AccountId>, window: Option<&str>) -> OracleResult {
    feed_addresses(FeedAddressesRequest {
        oracle_program_id: hex(ORACLE),
        price_source_id: hex(if source_program.is_some() { POOL } else { KEY }),
        price_source_program_id: source_program.map(hex),
        window_duration_ms: window.map(String::from),
    })
}

#[test]
fn a_key_source_hosts_its_current_tick_and_derives_its_windows_from_it() {
    let value = addresses(None, Some("2048000")).expect("addresses");
    assert_eq!(value["currentTickAccountIdHex"], json!(hex(KEY)));
    assert_eq!(value["currentTickAccountId"], json!(KEY.to_string()));
    assert_eq!(
        value["priceObservationsIdHex"],
        json!(hex(observations_of(KEY)))
    );
    assert_eq!(value["priceAccountIdHex"], json!(hex(price_of(KEY))));
}

#[test]
fn a_program_source_uses_its_programs_current_tick_pda() {
    let current_tick = pool_source().current_tick_account_id();
    assert_ne!(current_tick, POOL);
    let value = addresses(Some(AMM), Some("2048000")).expect("addresses");
    assert_eq!(value["currentTickAccountIdHex"], json!(hex(current_tick)));
    assert_eq!(
        value["priceObservationsIdHex"],
        json!(hex(observations_of(current_tick)))
    );
}

#[test]
fn without_a_window_only_the_current_tick_is_derived() {
    let value = addresses(None, None).expect("addresses");
    assert_eq!(value.as_object().expect("an object").len(), 2);
}

#[test]
fn bad_feeds_are_refused() {
    assert_eq!(error(addresses(None, Some("2047"))), "invalid_window");
    for bad in [
        "",
        "-1",
        "1e9",
        " 2048",
        "+2048",
        "2048.0",
        "18446744073709551616",
    ] {
        assert_eq!(
            error(addresses(None, Some(bad))),
            "invalid_numeric_value",
            "{bad:?}"
        );
    }
    let feed = |program: &str, source: &str| {
        feed_addresses(FeedAddressesRequest {
            oracle_program_id: program.to_owned(),
            price_source_id: source.to_owned(),
            price_source_program_id: None,
            window_duration_ms: None,
        })
    };
    assert_eq!(error(feed(&hex(ORACLE), "nope")), "invalid_account_id");
    assert_eq!(
        error(feed(&hex(ORACLE), &hex(AccountId::new([0; 32])))),
        "invalid_account_id"
    );
    assert_eq!(
        error(feed(&"AB".repeat(32), &hex(KEY))),
        "invalid_program_id"
    );
}

fn state_request(
    current_tick: AccountRead,
    window: Option<(AccountRead, AccountRead)>,
) -> FeedStateRequest {
    FeedStateRequest {
        oracle_program_id: hex(ORACLE),
        price_source_id: hex(KEY),
        price_source_program_id: None,
        window_duration_ms: window.as_ref().map(|_| WINDOW.to_string()),
        observations: window
            .as_ref()
            .map(|(observations, _)| observations.clone()),
        price: window.map(|(_, price)| price),
        current_tick,
    }
}

#[test]
fn a_feed_decodes_each_of_its_accounts() {
    let value = feed_state(state_request(
        current_tick(PriceSource::Key(KEY)),
        Some((observations(KEY, 2), price(KEY))),
    ))
    .expect("a feed");
    assert_eq!(
        value["currentTick"],
        json!({
            "accountId": KEY.to_string(),
            "accountIdHex": hex(KEY),
            "source": { "kind": "key", "accountId": KEY.to_string(), "accountIdHex": hex(KEY) },
            "tick": "-5",
            "lastUpdatedMs": "7000",
        })
    );
    let observations = &value["observations"];
    assert_eq!(observations["totalEntries"], json!("2"));
    assert_eq!(observations["windowDurationMs"], json!(WINDOW.to_string()));
    assert_eq!(observations["newestTimestampMs"], json!("2000"));
    assert_eq!(observations["newestTickCumulative"], json!("-5000"));
    assert_eq!(observations["lastRecordedTick"], json!("-5"));
    let price = &value["price"];
    assert_eq!(price["price"], json!(ONE.to_string()));
    assert_eq!(price["priceFractionalBits"], json!(64));
    assert_eq!(price["timestampMs"], json!("2000"));
    assert_eq!(price["baseAssetIdHex"], json!(hex(BASE)));
    assert_eq!(price["quoteAssetIdHex"], json!(hex(QUOTE)));
    assert_eq!(price["sourceIdHex"], json!(hex(KEY)));
    assert_eq!(price["confidenceInterval"], json!("0"));
}

#[test]
fn a_program_sources_current_tick_names_its_actor() {
    let source = pool_source();
    let value = feed_state(FeedStateRequest {
        price_source_id: hex(POOL),
        price_source_program_id: Some(hex(AMM)),
        ..state_request(current_tick(source), None)
    })
    .expect("a feed");
    assert_eq!(value["currentTick"]["source"]["kind"], json!("program"));
    assert_eq!(
        value["currentTick"]["source"]["accountIdHex"],
        json!(hex(POOL))
    );
    assert_eq!(
        value["currentTick"]["source"]["programIdHex"],
        json!(hex(AMM))
    );
}

#[test]
fn accounts_without_oracle_state_are_null() {
    let other_program = account_read(KEY, &[(OTHER_PROGRAM, &[1, 2, 3])]);
    for read in [unknown(KEY), empty(KEY), other_program] {
        let value = feed_state(state_request(
            read,
            Some((unknown(observations_of(KEY)), empty(price_of(KEY)))),
        ))
        .expect("a feed");
        assert_eq!(value["currentTick"], Value::Null);
        assert_eq!(value["observations"], Value::Null);
        assert_eq!(value["price"], Value::Null);
    }
}

#[test]
fn feed_state_refuses_bad_reads() {
    // Another kind of oracle state where the current tick should be.
    let swapped = with(
        KEY,
        &OracleState::Price(OraclePrice {
            base_asset: BASE,
            quote_asset: QUOTE,
            price: 1,
            timestamp: 0,
            source_id: KEY,
            confidence_interval: 0,
        }),
    );
    assert_eq!(
        error(feed_state(state_request(swapped, None))),
        "invalid_account_data"
    );
    let undecodable = account_read(KEY, &[(ORACLE, &[0xff, 0xff])]);
    assert_eq!(
        error(feed_state(state_request(undecodable, None))),
        "invalid_account_data"
    );
    let failed = AccountRead {
        status: String::from("backend_error"),
        ..unknown(KEY)
    };
    assert_eq!(
        error(feed_state(state_request(failed, None))),
        "account_read_failed"
    );
    // A read of another account than the feed's.
    assert_eq!(
        error(feed_state(state_request(unknown(POOL), None))),
        "bad_request"
    );
    // A window needs both its reads; no window takes none.
    let mut request = state_request(unknown(KEY), Some((unknown(KEY), unknown(KEY))));
    request.price = None;
    assert_eq!(error(feed_state(request)), "bad_request");
    let mut request = state_request(unknown(KEY), None);
    request.price = Some(unknown(price_of(KEY)));
    assert_eq!(error(feed_state(request)), "bad_request");
}

#[test]
fn an_empty_buffer_has_no_newest_entry() {
    let value = feed_state(state_request(
        current_tick(PriceSource::Key(KEY)),
        Some((observations(KEY, 0), price(KEY))),
    ))
    .expect("a feed");
    assert_eq!(value["observations"]["newestTimestampMs"], Value::Null);
}

// ── Plans ───────────────────────────────────────────────────────────────────────

fn create(read: AccountRead) -> OracleResult {
    create_current_tick_account_plan(CreateCurrentTickAccountPlanRequest {
        oracle_program_id: hex(ORACLE),
        price_source_id: hex(KEY),
        initial_price: ONE.to_string(),
        current_tick: read,
    })
}

#[test]
fn a_key_signs_the_creation_of_its_current_tick_at_its_own_account() {
    for read in [unknown(KEY), empty(KEY)] {
        let (mentions, message) = mentions(create(read));
        assert_eq!(mentions, [(KEY, ORACLE, true)]);
        assert_eq!(
            message,
            Message::CreateCurrentTickAccount { initial_price: ONE }
        );
    }
}

#[test]
fn creation_refuses_an_existing_current_tick() {
    assert_eq!(
        error(create(current_tick(PriceSource::Key(KEY)))),
        "already_initialized"
    );
    let mut request = CreateCurrentTickAccountPlanRequest {
        oracle_program_id: hex(ORACLE),
        price_source_id: hex(KEY),
        initial_price: String::from("-1"),
        current_tick: unknown(KEY),
    };
    assert_eq!(
        error(create_current_tick_account_plan(request.clone())),
        "invalid_numeric_value"
    );
    request.initial_price = String::from("340282366920938463463374607431768211456");
    assert_eq!(
        error(create_current_tick_account_plan(request)),
        "invalid_numeric_value"
    );
}

#[test]
fn every_plan_returns_the_feeds_addresses() {
    let value = create(unknown(KEY)).expect("a plan");
    assert_eq!(
        value["addresses"],
        json!({
            "currentTickAccountId": KEY.to_string(),
            "currentTickAccountIdHex": hex(KEY),
        })
    );
}

fn open(current_tick: AccountRead, observations: AccountRead, price: AccountRead) -> OracleResult {
    create_price_accounts_plan(CreatePriceAccountsPlanRequest {
        oracle_program_id: hex(ORACLE),
        price_source_id: hex(KEY),
        window_duration_ms: WINDOW.to_string(),
        base_asset_id: hex(BASE),
        quote_asset_id: hex(QUOTE),
        current_tick,
        observations,
        price,
    })
}

#[test]
fn a_key_opens_a_window_through_the_clock() {
    let (mentions, message) = mentions(open(
        current_tick(PriceSource::Key(KEY)),
        unknown(observations_of(KEY)),
        unknown(price_of(KEY)),
    ));
    assert_eq!(
        mentions,
        [
            (KEY, ORACLE, true),
            clock(),
            (observations_of(KEY), ORACLE, false),
            (price_of(KEY), ORACLE, false),
        ]
    );
    assert_eq!(
        message,
        Message::CreatePriceAccounts {
            window_duration: WINDOW,
            base_asset: BASE,
            quote_asset: QUOTE,
        }
    );
}

#[test]
fn opening_a_window_needs_the_current_tick_and_an_unopened_window() {
    assert_eq!(
        error(open(
            unknown(KEY),
            unknown(observations_of(KEY)),
            unknown(price_of(KEY))
        )),
        "account_not_initialized"
    );
    assert_eq!(
        error(open(
            current_tick(PriceSource::Key(KEY)),
            observations(KEY, 1),
            unknown(price_of(KEY))
        )),
        "already_initialized"
    );
    assert_eq!(
        error(open(
            current_tick(PriceSource::Key(KEY)),
            unknown(observations_of(KEY)),
            price(KEY)
        )),
        "already_initialized"
    );
    // The key's account holds another source's current tick.
    assert_eq!(
        error(open(
            with(
                KEY,
                &OracleState::CurrentTick(CurrentTickState {
                    source: pool_source(),
                    tick: 0,
                    last_updated: 0,
                    pending: None,
                })
            ),
            unknown(observations_of(KEY)),
            unknown(price_of(KEY))
        )),
        "price_source_mismatch"
    );
    let mut request = CreatePriceAccountsPlanRequest {
        oracle_program_id: hex(ORACLE),
        price_source_id: hex(KEY),
        window_duration_ms: String::from("2047"),
        base_asset_id: hex(BASE),
        quote_asset_id: hex(QUOTE),
        current_tick: current_tick(PriceSource::Key(KEY)),
        observations: unknown(observations_of(KEY)),
        price: unknown(price_of(KEY)),
    };
    assert_eq!(
        error(create_price_accounts_plan(request.clone())),
        "invalid_window"
    );
    request.window_duration_ms = WINDOW.to_string();
    request.quote_asset_id = String::from("quote");
    assert_eq!(
        error(create_price_accounts_plan(request)),
        "invalid_account_id"
    );
}

#[test]
fn a_key_updates_its_tick_through_the_clock() {
    let request = UpdateCurrentTickPlanRequest {
        oracle_program_id: hex(ORACLE),
        price_source_id: hex(KEY),
        price: (ONE * 2).to_string(),
        current_tick: current_tick(PriceSource::Key(KEY)),
    };
    let (mentions, message) = mentions(update_current_tick_plan(request.clone()));
    assert_eq!(mentions, [(KEY, ORACLE, true), clock()]);
    assert_eq!(message, Message::UpdateCurrentTick { price: ONE * 2 });

    let missing = UpdateCurrentTickPlanRequest {
        current_tick: unknown(KEY),
        ..request
    };
    assert_eq!(
        error(update_current_tick_plan(missing)),
        "account_not_initialized"
    );
}

fn record(
    source_program: Option<AccountId>,
    current_tick: AccountRead,
    observations: AccountRead,
) -> OracleResult {
    record_tick_plan(RecordTickPlanRequest {
        oracle_program_id: hex(ORACLE),
        price_source_id: hex(if source_program.is_some() { POOL } else { KEY }),
        price_source_program_id: source_program.map(hex),
        window_duration_ms: WINDOW.to_string(),
        current_tick,
        observations,
    })
}

#[test]
fn anyone_records_a_tick_unsigned() {
    let (mentions, message) = mentions(record(
        None,
        current_tick(PriceSource::Key(KEY)),
        observations(KEY, 1),
    ));
    assert_eq!(
        mentions,
        [
            (KEY, ORACLE, false),
            clock(),
            (observations_of(KEY), ORACLE, false)
        ]
    );
    assert_eq!(
        message,
        Message::RecordTick {
            window_duration: WINDOW
        }
    );
}

#[test]
fn a_program_sources_tick_is_recorded_at_its_current_tick_pda() {
    let current_tick_id = pool_source().current_tick_account_id();
    let (mentions, _) = mentions(record(
        Some(AMM),
        current_tick(pool_source()),
        observations(current_tick_id, 1),
    ));
    assert_eq!(
        mentions,
        [
            (current_tick_id, ORACLE, false),
            clock(),
            (observations_of(current_tick_id), ORACLE, false)
        ]
    );
}

#[test]
fn recording_needs_the_current_tick_and_the_window() {
    assert_eq!(
        error(record(None, unknown(KEY), observations(KEY, 1))),
        "account_not_initialized"
    );
    assert_eq!(
        error(record(
            None,
            current_tick(PriceSource::Key(KEY)),
            unknown(observations_of(KEY))
        )),
        "account_not_initialized"
    );
    // The window's observations address holds a price.
    let wrong = with(
        observations_of(KEY),
        &OracleState::Price(OraclePrice {
            base_asset: BASE,
            quote_asset: QUOTE,
            price: 1,
            timestamp: 0,
            source_id: KEY,
            confidence_interval: 0,
        }),
    );
    assert_eq!(
        error(record(None, current_tick(PriceSource::Key(KEY)), wrong)),
        "invalid_account_data"
    );
}

#[test]
fn observations_must_record_the_feeds_window() {
    // At the window's address, but another current tick's, or another window's.
    for read in [
        observations_at(observations_of(KEY), POOL, WINDOW, 2),
        observations_at(observations_of(KEY), KEY, WINDOW * 2, 2),
    ] {
        assert_eq!(
            error(record(
                None,
                current_tick(PriceSource::Key(KEY)),
                read.clone()
            )),
            "invalid_account_data"
        );
        assert_eq!(
            error(publish_with(
                current_tick(PriceSource::Key(KEY)),
                read,
                price(KEY)
            )),
            "invalid_account_data"
        );
    }
}

fn publish(current_tick: AccountRead, price: AccountRead) -> OracleResult {
    publish_with(current_tick, observations(KEY, 2), price)
}

fn publish_with(
    current_tick: AccountRead,
    observations: AccountRead,
    price: AccountRead,
) -> OracleResult {
    publish_price_plan(PublishPricePlanRequest {
        oracle_program_id: hex(ORACLE),
        price_source_id: hex(KEY),
        price_source_program_id: None,
        window_duration_ms: WINDOW.to_string(),
        current_tick,
        observations,
        price,
    })
}

#[test]
fn anyone_publishes_a_price_unsigned() {
    let (mentions, message) = mentions(publish(current_tick(PriceSource::Key(KEY)), price(KEY)));
    assert_eq!(
        mentions,
        [
            (KEY, ORACLE, false),
            clock(),
            (observations_of(KEY), ORACLE, false),
            (price_of(KEY), ORACLE, false),
        ]
    );
    assert_eq!(
        message,
        Message::PublishPrice {
            window_duration: WINDOW
        }
    );
    assert_eq!(
        error(publish(
            current_tick(PriceSource::Key(KEY)),
            unknown(price_of(KEY))
        )),
        "account_not_initialized"
    );
}

#[test]
fn a_binary_that_is_not_a_program_is_refused() {
    assert_eq!(
        error(program_id(ProgramIdRequest {
            elf: String::from("zz")
        })),
        "invalid_program_binary"
    );
    assert_eq!(
        error(program_id(ProgramIdRequest {
            elf: String::from("00112233")
        })),
        "invalid_program_binary"
    );
}
