use clock_core::clock_actor;
use lee_core::account::{AccountId, Actor};
use serde_json::json;
use stablecoin_core::{
    compute_engine_pda, compute_surplus_holding_pda, Message, ProtocolParameters,
};
use token_core::{TokenDefinition, TokenState};

use super::{StablecoinApiError, StablecoinResult};
use crate::{account::account_id_hex, AccountRead};

/// Root first. Grants attach to an (account, program) pair, even when two
/// actors share an account and the wallet only needs one signature.
pub(super) struct Plan {
    mentions: Vec<(Actor, bool)>,
}

impl Plan {
    pub fn new(account: AccountId, program: AccountId, signed: bool) -> Self {
        Self {
            mentions: vec![(Actor::new(account, program), signed)],
        }
    }

    pub fn add(&mut self, actor: Actor, signed: bool) {
        if let Some((_, grant)) = self.mentions.iter_mut().find(|(a, _)| *a == actor) {
            *grant |= signed;
        } else {
            self.mentions.push((actor, signed));
        }
    }

    pub fn engine(&mut self, program: AccountId) {
        self.add(Actor::new(compute_engine_pda(program), program), false);
    }

    pub fn accrual(&mut self, program: AccountId, params: &ProtocolParameters) {
        self.add(clock_actor(), false);
        self.add(
            Actor::new(params.stablecoin_definition_id, params.token_program_id),
            false,
        );
        self.add(
            Actor::new(
                compute_surplus_holding_pda(program),
                params.token_program_id,
            ),
            false,
        );
    }

    pub fn message(self, message: Message) -> StablecoinResult {
        let bytes =
            borsh::to_vec(&message).map_err(|_| StablecoinApiError::new("backend_error"))?;
        Ok(json!({
            "rootMention": 0,
            "accountIds": self.mentions.iter().map(|(a,_)| account_id_hex(a.account_id)).collect::<Vec<_>>(),
            "actorProgramIds": self.mentions.iter().map(|(a,_)| account_id_hex(a.program_account_id)).collect::<Vec<_>>(),
            "signingRequirements": self.mentions.iter().map(|(_,grant)| *grant).collect::<Vec<_>>(),
            "message": bytes,
        }))
    }
}

pub(super) fn definition(
    read: &AccountRead,
    actor: Actor,
    error: &'static str,
) -> Result<TokenDefinition, StablecoinApiError> {
    match borsh::from_slice(&read.state(actor)?) {
        Ok(TokenState::Definition(definition)) => Ok(definition),
        _ => Err(StablecoinApiError::new(error)),
    }
}

pub(super) fn holding_balance(
    read: &AccountRead,
    actor: Actor,
    definition: AccountId,
    error: &'static str,
) -> Result<u128, StablecoinApiError> {
    match borsh::from_slice(&read.state(actor)?) {
        Ok(TokenState::Holding(holding)) if holding.definition_id == definition => {
            Ok(holding.balance)
        }
        _ => Err(StablecoinApiError::new(error)),
    }
}
