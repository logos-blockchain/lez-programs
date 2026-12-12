//! Shared harness for the integration tests: real guests, run through LEZ's public
//! execution on a `V03State`, and through its privacy-preserving circuit ([`private`]).
//!
//! Handler tests (in each program crate) cover one message at a time; these cover what only
//! the engine decides: declared actors, admission, authority passed on by explicit grants,
//! async messages, and a failing actor failing the whole transaction.

pub mod private;

use std::borrow::Cow;

use borsh::BorshSerialize;
use clock_core::{clock_account_id, clock_actor, ClockAccountData, CLOCK_PROGRAM_ACCOUNT_ID};
pub use lee::test_utils::TestSigner;
use lee::{
    error::LeeError,
    program::Program,
    public_transaction::Message,
    test_utils::{signed_by, witness_for},
    PublicTransaction, V03State,
};
use lee_core::{
    account::{Account, AccountId, Actor},
    program::TransactionEvent,
};

/// A state with `elfs` deployed, and each program's account id, in order.
///
/// `with_programs` seeds a program as the loader's deploy would, at
/// `AccountId::from_builtin_program(image_id)`.
#[must_use]
pub fn deploy(elfs: &[&'static [u8]]) -> (V03State, Vec<AccountId>) {
    let programs: Vec<Program> = elfs
        .iter()
        .map(|elf| Program::new(Cow::Borrowed(*elf)).expect("the guest loads"))
        .collect();
    let ids = programs
        .iter()
        .map(|program| AccountId::from_builtin_program(program.id()))
        .collect();
    (V03State::new().with_programs(programs), ids)
}

/// A state with each ELF deployed at the given program account id, as a loader deploy to a
/// fresh header would. The same ELF at two ids is two programs.
#[must_use]
pub fn deploy_at(programs: &[(AccountId, &'static [u8])]) -> V03State {
    V03State::new().with_programs_at(programs.iter().map(|(id, elf)| {
        (
            *id,
            Program::new(Cow::Borrowed(*elf)).expect("the guest loads"),
            true,
        )
    }))
}

/// Submits a public transaction with `message` to `root`, declaring `declared` and signed by
/// `signers` at their current nonces. Each declared actor of a signer's account is marked
/// `Signer`, so the signature authorizes it (on the root call; see LEZ's grants).
pub fn submit(
    state: &mut V03State,
    root: Actor,
    declared: &[Actor],
    signers: &[&TestSigner],
    message: &impl BorshSerialize,
) -> Result<Vec<TransactionEvent>, LeeError> {
    let nonces = signers
        .iter()
        .map(|signer| {
            let id = signer.account_id();
            (id, state.get_account_by_id(id).nonce)
        })
        .collect();
    let declared = signed_by(
        declared.iter().copied(),
        signers.iter().map(|s| s.account_id()),
    );
    let tx =
        Message::try_new(root, declared, nonces, message).expect("the transaction message encodes");
    let witness_set = witness_for(&tx, signers);
    state.transition_from_public_transaction(&PublicTransaction::new(tx, witness_set), 1, 0)
}

/// A test signer: a public account's secret, its key rotating with every nonce; `byte` picks it.
#[must_use]
pub const fn key(byte: u8) -> TestSigner {
    TestSigner::new(byte)
}

/// The public account a signer controls.
#[must_use]
pub fn account(signer: &TestSigner) -> AccountId {
    signer.account_id()
}

/// Checks the guest exit code and that the executor metered the rejected call.
#[track_caller]
pub fn assert_refused<T: std::fmt::Debug>(
    result: &Result<T, LeeError>,
    expected_code: std::num::NonZeroU8,
    reason: &str,
) {
    assert!(
        matches!(result, Err(LeeError::ProgramExitedWithCode { code, cycles })
            if *code == u32::from(expected_code.get()) && *cycles > 0),
        "expected a metered exit with code {expected_code} for {reason:?}, got {result:?}"
    );
}

/// Adds LEZ's clock, at block 1 and `timestamp`. Handlers read the clock's time; the chain ticks
/// it after every block, which the tests do with [`tick`].
#[must_use]
pub fn with_clock(state: V03State, timestamp: u64) -> V03State {
    let clock = ClockAccountData {
        block_id: 1,
        timestamp,
    };
    state
        .with_programs_at([(clock_account_id(), programs::clock(), true)])
        .with_public_accounts([(
            CLOCK_PROGRAM_ACCOUNT_ID,
            Account::default().with_actor_state(clock_account_id(), clock.to_bytes().into()),
        )])
}

/// Ends the block: the clock moves to the next block at `timestamp`, as the sequencer's last
/// transaction would.
pub fn tick(state: &mut V03State, timestamp: u64) {
    let block_id = clock(state)
        .block_id
        .checked_add(1)
        .expect("block id fits in u64");
    submit(
        state,
        clock_actor(),
        &[clock_actor()],
        &[],
        &clock_core::Message::Tick {
            timestamp,
            block_id,
        },
    )
    .expect("the clock ticks");
}

/// The clock's block id and timestamp.
#[must_use]
pub fn clock(state: &V03State) -> ClockAccountData {
    let account = state.get_account_by_id(CLOCK_PROGRAM_ACCOUNT_ID);
    ClockAccountData::from_bytes(account.data.actor_state(clock_account_id()))
}
