//! The oracle module's FFI against the real TWAP oracle guest, with LEZ's clock.
//!
//! Each plan is submitted the way the wallet sends it: every mention is a declared actor, the
//! root mention receives the message, and the signing mentions sign. This is what proves the
//! plans' actors and signers are what the program accepts; `oracle_ffi`'s own tests only check
//! them against the transaction table.

use borsh::BorshSerialize;
use integration_test_methods::PRICE_SOURCE_ELF;
use integration_tests::{account, deploy_at, key, submit, tick, with_clock};
use lee::{error::LeeError, test_utils::TestSigner, V03State};
use lee_core::{
    account::{AccountId, Actor},
    program::PdaSeed,
};
use oracle_ffi::{
    AccountRead, ActorStateEntry, CreateCurrentTickAccountPlanRequest,
    CreatePriceAccountsPlanRequest, FeedStateRequest, OracleResult, PublishPricePlanRequest,
    RecordTickPlanRequest, UpdateCurrentTickPlanRequest, WalletAccount,
};
use serde_json::{json, Value};
use twap_oracle_core::{
    compute_current_tick_account_pda_seed, compute_oracle_price_account_pda,
    compute_price_observations_pda, Message, PriceSource,
};
use twap_oracle_methods::TWAP_ORACLE_ELF;

const ORACLE: AccountId = AccountId::new([0xC0; 32]);
const SOURCE_PROGRAM: AccountId = AccountId::new([0xC1; 32]);
const BASE: AccountId = AccountId::new([0xB0; 32]);
const QUOTE: AccountId = AccountId::new([0xB1; 32]);

const T0: u64 = 1_700_000_000_000;
/// A sampling interval of 1000 ms.
const WINDOW: u64 = 2_048_000;
const ONE: u128 = 1 << 64;

/// The price source guest's message (`methods/guest/src/bin/price_source.rs`).
#[derive(BorshSerialize)]
enum SourceMessage {
    Forward {
        to: Actor,
        message: Vec<u8>,
        seeds: Vec<PdaSeed>,
    },
}

fn hex_id(id: AccountId) -> String {
    hex::encode(id.into_value())
}

fn parse_id(value: &Value) -> AccountId {
    let bytes: [u8; 32] = hex::decode(value.as_str().expect("an id string"))
        .expect("hex")
        .try_into()
        .expect("32 bytes");
    AccountId::new(bytes)
}

fn field(value: &Value, key: &str) -> Value {
    value
        .get(key)
        .cloned()
        .unwrap_or_else(|| panic!("{key} is missing from {value}"))
}

fn ids(value: &Value) -> Vec<AccountId> {
    value
        .as_array()
        .expect("an id array")
        .iter()
        .map(parse_id)
        .collect()
}

struct Chain {
    state: V03State,
}

impl Chain {
    fn new() -> Self {
        let state = deploy_at(&[
            (ORACLE, TWAP_ORACLE_ELF),
            (SOURCE_PROGRAM, PRICE_SOURCE_ELF),
        ]);
        Self {
            state: with_clock(state, T0),
        }
    }

    /// Submits a plan as the wallet would, signing with whichever of `keys` it asks for.
    fn send(&mut self, plan: OracleResult, keys: &[&TestSigner]) -> Result<(), LeeError> {
        let plan = field(&plan.expect("the plan builds"), "plan");
        let accounts = ids(&field(&plan, "accountIds"));
        let programs = ids(&field(&plan, "actorPrograms"));
        let signs: Vec<bool> =
            serde_json::from_value(field(&plan, "signingRequirements")).expect("signers");
        let root = usize::try_from(field(&plan, "rootMention").as_u64().expect("rootMention"))
            .expect("an index");
        let bytes: Vec<u8> = serde_json::from_value(field(&plan, "message")).expect("message");

        assert_eq!(parse_id(&field(&plan, "programId")), ORACLE);
        assert_eq!(programs.len(), accounts.len());
        assert_eq!(signs.len(), accounts.len());
        // The harness Borsh-encodes the message; that must give back the plan's bytes.
        let message: Message = borsh::from_slice(&bytes).expect("an oracle message");
        assert_eq!(borsh::to_vec(&message).expect("encodes"), bytes);

        let signers: Vec<&TestSigner> = accounts
            .iter()
            .zip(&signs)
            .filter(|(_, signs)| **signs)
            .map(|(id, _)| {
                *keys
                    .iter()
                    .find(|key| account(key) == *id)
                    .expect("a key for every signing mention")
            })
            .collect();
        let declared: Vec<Actor> = accounts
            .iter()
            .zip(&programs)
            .map(|(id, program)| Actor::new(*id, *program))
            .collect();
        let root = *declared.get(root).expect("the root is a mention");
        assert_eq!(root.program_account_id, ORACLE);
        submit(&mut self.state, root, &declared, &signers, &message).map(|_| ())
    }

    /// The account as `lez_core` would report it, reduced to its oracle entry.
    fn read(&self, id: AccountId) -> AccountRead {
        let account = self.state.get_account_by_id(id);
        let data = account.data.actor_state(ORACLE);
        AccountRead {
            id: hex_id(id),
            status: String::from("ok"),
            account: Some(WalletAccount {
                nonce: account.nonce.0.to_string(),
                actor_states: if data.is_empty() {
                    vec![]
                } else {
                    vec![ActorStateEntry {
                        program: hex_id(ORACLE),
                        data: hex::encode(data),
                    }]
                },
            }),
        }
    }

    fn feed(&self, source: AccountId, source_program: Option<AccountId>) -> Value {
        let current_tick = feed_source(source, source_program).current_tick_account_id();
        oracle_ffi::feed_state(FeedStateRequest {
            oracle_program_id: hex_id(ORACLE),
            price_source_id: hex_id(source),
            price_source_program_id: source_program.map(hex_id),
            window_duration_ms: Some(WINDOW.to_string()),
            current_tick: self.read(current_tick),
            observations: Some(self.read(observations_of(current_tick))),
            price: Some(self.read(price_of(current_tick))),
        })
        .expect("a feed")
    }

    fn record(&mut self, source: AccountId, source_program: Option<AccountId>) {
        let current_tick = feed_source(source, source_program).current_tick_account_id();
        let plan = oracle_ffi::record_tick_plan(RecordTickPlanRequest {
            oracle_program_id: hex_id(ORACLE),
            price_source_id: hex_id(source),
            price_source_program_id: source_program.map(hex_id),
            window_duration_ms: WINDOW.to_string(),
            current_tick: self.read(current_tick),
            observations: self.read(observations_of(current_tick)),
        });
        self.send(plan, &[]).expect("anyone records");
    }

    fn publish(&mut self, source: AccountId, source_program: Option<AccountId>) {
        let current_tick = feed_source(source, source_program).current_tick_account_id();
        let plan = oracle_ffi::publish_price_plan(PublishPricePlanRequest {
            oracle_program_id: hex_id(ORACLE),
            price_source_id: hex_id(source),
            price_source_program_id: source_program.map(hex_id),
            window_duration_ms: WINDOW.to_string(),
            current_tick: self.read(current_tick),
            observations: self.read(observations_of(current_tick)),
            price: self.read(price_of(current_tick)),
        });
        self.send(plan, &[]).expect("anyone publishes");
    }
}

fn feed_source(source: AccountId, source_program: Option<AccountId>) -> PriceSource {
    match source_program {
        None => PriceSource::Key(source),
        Some(program) => PriceSource::program(Actor::new(source, program)),
    }
}

fn observations_of(current_tick: AccountId) -> AccountId {
    compute_price_observations_pda(ORACLE, current_tick, WINDOW)
}

fn price_of(current_tick: AccountId) -> AccountId {
    compute_oracle_price_account_pda(ORACLE, current_tick, WINDOW)
}

#[test]
fn a_key_source_runs_its_feed_through_the_plans() {
    let mut chain = Chain::new();
    let source = key(1);
    let k = account(&source);
    assert_eq!(chain.feed(k, None)["currentTick"], Value::Null);

    let plan = oracle_ffi::create_current_tick_account_plan(CreateCurrentTickAccountPlanRequest {
        oracle_program_id: hex_id(ORACLE),
        price_source_id: hex_id(k),
        initial_price: ONE.to_string(),
        current_tick: chain.read(k),
    });
    chain.send(plan, &[&source]).expect("create");
    let feed = chain.feed(k, None);
    assert_eq!(feed["currentTick"]["tick"], json!("0"));
    assert_eq!(feed["currentTick"]["source"]["kind"], json!("key"));
    assert_eq!(feed["price"], Value::Null);

    let plan = oracle_ffi::create_price_accounts_plan(CreatePriceAccountsPlanRequest {
        oracle_program_id: hex_id(ORACLE),
        price_source_id: hex_id(k),
        window_duration_ms: WINDOW.to_string(),
        base_asset_id: hex_id(BASE),
        quote_asset_id: hex_id(QUOTE),
        current_tick: chain.read(k),
        observations: chain.read(observations_of(k)),
        price: chain.read(price_of(k)),
    });
    chain.send(plan, &[&source]).expect("open the window");
    let feed = chain.feed(k, None);
    assert_eq!(feed["observations"]["totalEntries"], json!("1"));
    assert_eq!(feed["price"]["price"], json!(ONE.to_string()));
    assert_eq!(feed["price"]["timestampMs"], json!(T0.to_string()));
    assert_eq!(feed["price"]["baseAssetIdHex"], json!(hex_id(BASE)));
    assert_eq!(feed["price"]["quoteAssetIdHex"], json!(hex_id(QUOTE)));

    // The price doubles, and holds for two sampling intervals.
    let plan = oracle_ffi::update_current_tick_plan(UpdateCurrentTickPlanRequest {
        oracle_program_id: hex_id(ORACLE),
        price_source_id: hex_id(k),
        price: (ONE * 2).to_string(),
        current_tick: chain.read(k),
    });
    chain.send(plan, &[&source]).expect("update");
    let doubled = chain.feed(k, None)["currentTick"]["tick"].clone();
    assert_ne!(doubled, json!("0"));

    tick(&mut chain.state, T0 + 1_000);
    chain.record(k, None);
    tick(&mut chain.state, T0 + 2_000);
    chain.record(k, None);
    assert_eq!(
        chain.feed(k, None)["observations"]["totalEntries"],
        json!("3")
    );

    chain.publish(k, None);
    let feed = chain.feed(k, None);
    assert_eq!(
        feed["price"]["timestampMs"],
        json!((T0 + 2_000).to_string())
    );
    let published: u128 = feed["price"]["price"]
        .as_str()
        .expect("a decimal")
        .parse()
        .expect("a u128");
    // The first interval held 1.0, the second 2.0 (clamped by MAX_TICK_DELTA): above 1.0.
    assert!(published > ONE, "{published}");
}

#[test]
fn a_program_sources_feed_is_kept_by_the_permissionless_plans() {
    let mut chain = Chain::new();
    let pool = key(2);
    let p = account(&pool);
    let source = PriceSource::program(Actor::new(p, SOURCE_PROGRAM));
    let current_tick = source.current_tick_account_id();
    let oracle = |id| Actor::new(id, ORACLE);
    let clock = clock_core::clock_actor();

    // The source program opens its feed; a wallet can't, so the module has no plan for it.
    let forward =
        |chain: &mut Chain, message: &Message, seeds: Vec<PdaSeed>, declared: &[Actor]| {
            let mut actors = vec![Actor::new(p, SOURCE_PROGRAM)];
            actors.extend_from_slice(declared);
            submit(
                &mut chain.state,
                Actor::new(p, SOURCE_PROGRAM),
                &actors,
                &[&pool],
                &SourceMessage::Forward {
                    to: oracle(current_tick),
                    message: borsh::to_vec(message).expect("encodes"),
                    seeds,
                },
            )
            .expect("the source forwards");
        };
    forward(
        &mut chain,
        &Message::CreateCurrentTickAccount { initial_price: ONE },
        vec![compute_current_tick_account_pda_seed(p)],
        &[oracle(current_tick)],
    );
    forward(
        &mut chain,
        &Message::CreatePriceAccounts {
            window_duration: WINDOW,
            base_asset: BASE,
            quote_asset: QUOTE,
        },
        vec![],
        &[
            oracle(current_tick),
            clock,
            oracle(observations_of(current_tick)),
            oracle(price_of(current_tick)),
        ],
    );

    let feed = chain.feed(p, Some(SOURCE_PROGRAM));
    assert_eq!(feed["currentTickAccountIdHex"], json!(hex_id(current_tick)));
    assert_eq!(feed["currentTick"]["source"]["kind"], json!("program"));
    assert_eq!(
        feed["currentTick"]["source"]["programIdHex"],
        json!(hex_id(SOURCE_PROGRAM))
    );

    tick(&mut chain.state, T0 + 1_000);
    chain.record(p, Some(SOURCE_PROGRAM));
    assert_eq!(
        chain.feed(p, Some(SOURCE_PROGRAM))["observations"]["totalEntries"],
        json!("2")
    );
    chain.publish(p, Some(SOURCE_PROGRAM));
    assert_eq!(
        chain.feed(p, Some(SOURCE_PROGRAM))["price"]["timestampMs"],
        json!((T0 + 1_000).to_string())
    );
}
