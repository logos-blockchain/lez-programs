//! Metered settlement of production actors' public messages.

use std::num::NonZeroU8;

use borsh::BorshSerialize;
use fee_core::market::MAX_GAS_EXEC;
use integration_tests::{deploy, key};
use lee::{
    error::LeeError,
    public_transaction::Message,
    test_utils::{signed_by, witness_for},
    ExecutionCharge, PublicTransaction, V03State, ValidatedStateDiff,
};
use lee_core::{
    account::{Account, AccountId, Actor, ActorState, Nonce},
    program::TransactionEvent,
};
use program_revert::{ARITHMETIC, INSUFFICIENT_BALANCE, INVALID_INPUT};
use token_core::{
    event::{TokenEvent as _, Transferred},
    TokenDefinition, TokenHolding, TokenState,
};

const DEFINITION: AccountId = AccountId::new([0x30; 32]);

fn holding(balance: u128) -> ActorState {
    TokenState::Holding(TokenHolding {
        definition_id: DEFINITION,
        balance,
    })
    .encode()
    .into()
}

struct ActorCall {
    state: V03State,
    tx: PublicTransaction,
    root: Actor,
    recipient: Actor,
}

impl ActorCall {
    fn transfer(sender_state: ActorState, recipient_state: ActorState, amount: u128) -> Self {
        Self::new(
            token_methods::TOKEN_ELF,
            sender_state,
            recipient_state,
            token_core::Message::Transfer {
                to: key(2).account_id(),
                amount,
            },
        )
    }

    fn new(
        elf: &'static [u8],
        root_state: ActorState,
        recipient_state: ActorState,
        payload: impl BorshSerialize,
    ) -> Self {
        let (state, ids) = deploy(&[elf]);
        let [program] = ids[..] else {
            panic!("one program deployed")
        };
        let signer = key(1);
        let sender = Actor::new(signer.account_id(), program);
        let recipient = Actor::new(key(2).account_id(), program);
        let state = state.with_public_accounts([
            (
                sender.account_id,
                Account::default().with_actor_state(program, root_state),
            ),
            (
                recipient.account_id,
                Account::default().with_actor_state(program, recipient_state),
            ),
        ]);
        let message = Message::try_new(
            sender,
            signed_by([sender, recipient], [sender.account_id]),
            [(sender.account_id, Nonce(0))].into(),
            payload,
        )
        .expect("the message encodes");
        let witness = witness_for(&message, &[&signer]);
        Self {
            state,
            tx: PublicTransaction::new(message, witness),
            root: sender,
            recipient,
        }
    }

    fn actor_states(&self) -> [ActorState; 2] {
        [self.root, self.recipient].map(|actor| {
            self.state
                .get_account_by_id(actor.account_id)
                .data
                .actor_state(actor.program_account_id)
                .clone()
        })
    }

    fn settle(&mut self) -> (ExecutionCharge, Vec<TransactionEvent>) {
        let (charge, result) = ValidatedStateDiff::from_public_transaction_metered(
            &self.tx,
            &self.state,
            1,
            0,
            MAX_GAS_EXEC,
        );
        let diff = result.expect("an authenticated public call yields an applicable diff");
        if charge.revert.is_some() {
            assert!(
                diff.public_diff().is_empty(),
                "a revert must drop all actor writes"
            );
        }
        let events = self.state.apply_state_diff(diff).expect("the diff applies");
        assert_eq!(
            self.state.get_account_by_id(self.root.account_id).nonce,
            Nonce(1)
        );
        assert_eq!(
            self.state
                .get_account_by_id(self.recipient.account_id)
                .nonce,
            Nonce(0)
        );
        (charge, events)
    }

    /// Compare settlement with the typed failure from the same transaction. The error carries
    /// only the failing actor's cycles; the charge also includes its successful predecessors.
    fn reverted(&mut self) -> (u64, LeeError) {
        let before = self.actor_states();
        let Err(error) = ValidatedStateDiff::from_public_transaction_with_cycle_budget(
            &self.tx,
            &self.state,
            1,
            0,
            MAX_GAS_EXEC,
        ) else {
            panic!("the actor call must fail");
        };
        let (charge, events) = self.settle();
        assert_eq!(charge.revert, Some(error.to_string()));
        assert!(events.is_empty());
        assert_eq!(self.actor_states(), before);
        (charge.cycles, error)
    }

    fn assert_root_exit(&mut self, expected: NonZeroU8, program: &str) {
        let (charged, error) = self.reverted();
        let LeeError::ProgramExitedWithCode { code, cycles } = error else {
            panic!("expected {program} to return a metered exit, got {error:?}");
        };
        assert_eq!(code, u32::from(expected.get()), "{program} exit code");
        assert_eq!(charged, cycles, "{program} root charge");
        assert!(
            (1..MAX_GAS_EXEC).contains(&charged),
            "{program} charged {charged}"
        );
    }
}

#[test]
fn insufficient_balance_charges_only_the_root_actor() {
    ActorCall::transfer(holding(10), holding(0), 11)
        .assert_root_exit(INSUFFICIENT_BALANCE, "token");
}

#[test]
fn minting_past_maximum_supply_is_a_metered_arithmetic_exit() {
    let definition_id = key(1).account_id();
    let definition = TokenState::Definition(TokenDefinition {
        name: "Full supply".to_owned(),
        total_supply: u128::MAX,
        authority: Some(definition_id),
    });
    let recipient = TokenState::Holding(TokenHolding {
        definition_id,
        balance: u128::MAX,
    });
    let message = token_core::Message::Mint {
        definition: definition_id,
        to: key(2).account_id(),
        amount: 1,
    };
    ActorCall::new(
        token_methods::TOKEN_ELF,
        definition.encode().into(),
        recipient.encode().into(),
        message,
    )
    .assert_root_exit(ARITHMETIC, "token");
}

#[test]
fn all_production_actors_meter_an_empty_public_message() {
    // Borsh encodes unit as zero bytes. Each public message enum requires a variant tag.
    for (name, elf) in [
        ("token", token_methods::TOKEN_ELF),
        ("nft", nft_methods::NFT_ELF),
        ("ata", ata_methods::ATA_ELF),
        ("amm", amm_methods::AMM_ELF),
        ("twap_oracle", twap_oracle_methods::TWAP_ORACLE_ELF),
        ("stablecoin", stablecoin_methods::STABLECOIN_ELF),
        (
            "token_mint_authority",
            token_mint_authority_methods::TOKEN_MINT_AUTHORITY_ELF,
        ),
    ] {
        ActorCall::new(elf, ActorState::empty(), ActorState::empty(), ())
            .assert_root_exit(INVALID_INPUT, name);
    }
}

#[test]
fn recipient_rejection_rolls_back_the_debit_and_charges_both_actors() {
    let (charged, error) = ActorCall::transfer(holding(10), ActorState::empty(), 10).reverted();
    let LeeError::ProgramExitedWithCode { code, cycles } = error else {
        panic!("expected a metered rejection at the recipient, got {error:?}");
    };
    assert_eq!(code, u32::from(INVALID_INPUT.get()));
    assert!(cycles > 0 && charged > cycles && charged < MAX_GAS_EXEC);
}

#[test]
fn corrupt_token_owned_state_still_costs_the_full_budget() {
    let (charged, error) = ActorCall::transfer(vec![0xff].into(), holding(0), 1).reverted();
    assert!(
        matches!(error, LeeError::ProgramExecutionFailed(_)),
        "{error:?}"
    );
    assert_eq!(charged, MAX_GAS_EXEC);
}

#[test]
fn transferring_the_entire_balance_settles_and_emits_the_transfer() {
    let mut transfer = ActorCall::transfer(holding(10), holding(0), 10);
    let (charge, events) = transfer.settle();
    assert_eq!(charge.revert, None);
    assert!((1..MAX_GAS_EXEC).contains(&charge.cycles));
    assert_eq!(transfer.actor_states(), [holding(0), holding(10)]);
    let [event] = events.as_slice() else {
        panic!("expected one transfer event, got {events:?}");
    };
    assert_eq!(
        event.event,
        Transferred {
            definition: DEFINITION,
            from: transfer.root.account_id,
            to: transfer.recipient.account_id,
            amount: 10,
        }
        .to_program_event()
    );
}
