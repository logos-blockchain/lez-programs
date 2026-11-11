//! ATA with private accounts. Holdings stay public PDAs; a private owner authorizes its ATA
//! actor with its authorization key. A credit to a private holding waits for its recipient,
//! unless the transaction promotes it, which needs that holding in the transaction.

use ata_core::Message;
use integration_tests::{
    account, key,
    private::{Pending, PrivateAccount, PrivateCall},
};
use lee::error::LeeError;
use lee_core::account::{AccountId, Actor};
use token_core::{TokenHolding, TokenState};

use super::Chain;

fn holding(definition: AccountId, balance: u128) -> Vec<u8> {
    TokenState::Holding(TokenHolding {
        definition_id: definition,
        balance,
    })
    .encode()
}

impl Chain {
    fn send(&mut self, call: PrivateCall<'_>) -> Result<(), LeeError> {
        let programs = self.programs();
        call.submit(&mut self.state, &programs)
    }

    /// Initializes `holder`'s private token holding of `definition`.
    fn initialize_private(&mut self, holder: &mut PrivateAccount, definition: AccountId) {
        let call = PrivateCall::to(
            Actor::new(holder.id(), self.token),
            &token_core::Message::InitializeHolding { definition },
        )
        .authorized(holder)
        .public(Actor::new(definition, self.token));
        self.send(call).expect("private initialization succeeds");
        holder.settle(&self.state, self.token, holding(definition, 0));
    }

    /// The private `owner`'s ATA transferring `amount` of `definition` to the public `to`.
    fn private_transfer<'a>(
        &self,
        owner: &PrivateAccount,
        definition: AccountId,
        to: AccountId,
        amount: u128,
    ) -> PrivateCall<'a> {
        PrivateCall::to(
            Actor::new(owner.id(), self.ata),
            &Message::Transfer {
                token_program_id: self.token,
                definition,
                to,
                amount,
            },
        )
        .public(Actor::new(
            self.holding(self.token, owner.id(), definition),
            self.token,
        ))
        .public(Actor::new(to, self.token))
    }
}

#[test]
fn a_private_owner_spends_from_its_public_ata() {
    let mut chain = Chain::new();
    let (definition, issuer) = chain.token_definition(100);
    let mut owner = PrivateAccount::new(40);
    let source = chain.create(owner.id(), definition);
    chain.fund(&issuer, source, 100);
    let before = chain.state.clone();

    let witnessed_only = chain
        .private_transfer(&owner, definition, account(&issuer), 30)
        .witnessed(&owner);
    let refused = chain.send(witnessed_only);
    assert!(
        matches!(&refused, Err(error) if format!("{error:?}").contains("ATA owner must authorize spending")),
        "{refused:?}"
    );
    assert!(chain.state == before, "a refused spend changes nothing");

    let authorized = chain
        .private_transfer(&owner, definition, account(&issuer), 30)
        .authorized(&owner);
    chain.send(authorized).expect("the private owner spends");
    owner.settle(&chain.state, chain.ata, Vec::new());

    assert_eq!(chain.balance(source), 70);
    assert_eq!(chain.balance(account(&issuer)), 30);
    assert_eq!(chain.publications(), 0);
}

#[test]
fn a_credit_to_a_private_holding_waits_for_its_recipient() {
    let mut chain = Chain::new();
    let (definition, issuer) = chain.token_definition(100);
    let alice = key(1);
    let source = chain.create(account(&alice), definition);
    chain.fund(&issuer, source, 100);
    let mut carol = PrivateAccount::new(41);
    chain.initialize_private(&mut carol, definition);

    // Alice pays Carol without Carol: the debit commits now, the credit is published.
    let ata = Actor::new(account(&alice), chain.ata);
    let pay = PrivateCall::to(
        ata,
        &Message::Transfer {
            token_program_id: chain.token,
            definition,
            to: carol.id(),
            amount: 25,
        },
    )
    .signer(&alice)
    .public(ata)
    .public(Actor::new(source, chain.token))
    .recover(&carol);
    chain.send(pay).expect("Alice pays Carol");
    assert_eq!(chain.balance(source), 75);
    assert_eq!(carol.actor_state(chain.token), holding(definition, 0));

    // Carol receives when she chooses.
    let pending = Pending::from(&chain.state, 0)
        .into_iter()
        .find(|message| message.is_for(&carol))
        .expect("a credit waits for Carol");
    chain
        .send(pending.receive(&chain.state, &carol))
        .expect("Carol receives");
    carol.settle(&chain.state, chain.token, holding(definition, 25));
}

#[test]
fn a_promoted_credit_settles_into_the_owners_own_private_holding() {
    let mut chain = Chain::new();
    let (definition, issuer) = chain.token_definition(100);
    let mut owner = PrivateAccount::new(42);
    let source = chain.create(owner.id(), definition);
    chain.fund(&issuer, source, 100);
    chain.initialize_private(&mut owner, definition);
    let published = chain.publications();

    // The owner moves funds from its public ATA into its own private holding, in one
    // transaction: it holds that holding's state, so it can promote the credit.
    let call = PrivateCall::to(
        Actor::new(owner.id(), chain.ata),
        &Message::Transfer {
            token_program_id: chain.token,
            definition,
            to: owner.id(),
            amount: 60,
        },
    )
    .authorized(&owner)
    .public(Actor::new(source, chain.token))
    .promote(&owner);
    chain.send(call).expect("the promoted credit settles");

    owner.settle(&chain.state, chain.token, holding(definition, 60));
    assert_eq!(chain.balance(source), 40);
    assert_eq!(
        chain.publications(),
        published,
        "nothing waits in the mailbox"
    );
}
