use std::collections::HashSet;

use amm_core::{compute_protocol_fee_pda, AmmConfig, Message};
use lee_core::account::{AccountId, Actor};
use serde_json::{json, Value};
use twap_oracle_core::{compute_oracle_price_account_pda, compute_price_observations_pda};

use super::pair::PairIds;
use crate::account::{account_id_hex, parse_program_id};

/// The wallet signs with accounts and attaches the resulting grants to selected actors.
#[derive(Default)]
struct Plan {
    actors: Vec<Actor>,
    signers: HashSet<Actor>,
}

impl Plan {
    fn add(&mut self, account: AccountId, program: AccountId, authorized: bool) {
        let actor = Actor::new(account, program);
        if authorized {
            self.signers.insert(actor);
        }
        if !self.actors.contains(&actor) {
            self.actors.push(actor);
        }
    }

    fn response(self, program: &str, message: Vec<u8>) -> Value {
        json!({
            "programId": program,
            "rootMention": 0,
            "accountIds": self.actors.iter().map(|a| account_id_hex(a.account_id)).collect::<Vec<_>>(),
            "actorProgramIds": self.actors.iter().map(|a| account_id_hex(a.program_account_id)).collect::<Vec<_>>(),
            "signingRequirements": self.actors.iter().map(|a| self.signers.contains(a)).collect::<Vec<_>>(),
            "message": message,
        })
    }
}

pub(super) fn initialize_lp_holding_plan(
    pair: &PairIds,
    holding: AccountId,
) -> Result<Value, String> {
    let mut plan = Plan::default();
    plan.add(holding, pair.token_program, true);
    plan.add(pair.lp_definition, pair.token_program, false);
    let message = token_core::Message::InitializeHolding {
        definition: pair.lp_definition,
    };
    let bytes = borsh::to_vec(&message).map_err(|error| error.to_string())?;
    Ok(plan.response(&account_id_hex(pair.token_program), bytes))
}

pub(super) fn pool_plan(program: &str, pair: PairIds, message: Message) -> Result<Value, String> {
    let amm = parse_program_id(program)?;
    let bytes = borsh::to_vec(&message).map_err(|e| e.to_string())?;
    let mut plan = Plan::default();
    let creates_pool = matches!(message, Message::NewDefinition { .. });
    let root = if creates_pool { pair.config } else { pair.pool };
    plan.add(root, amm, false);
    plan.add(pair.config, amm, false);
    plan.add(pair.pool, amm, false);
    plan.add(pair.current_tick, pair.twap_oracle_program, false);
    plan.add(pair.vault_a, pair.token_program, false);
    plan.add(pair.vault_b, pair.token_program, false);
    let mut window_actors = None;
    match message {
        Message::NewDefinition {
            user_holding_a,
            user_holding_b,
            user_holding_lp,
            ..
        } => {
            plan.add(pair.lp_definition, pair.token_program, false);
            plan.add(pair.lp_lock_holding, pair.token_program, false);
            for token in [pair.token_a, pair.token_b] {
                plan.add(
                    compute_protocol_fee_pda(amm, pair.config, token),
                    pair.token_program,
                    false,
                );
            }
            plan.add(user_holding_a, pair.token_program, true);
            plan.add(user_holding_b, pair.token_program, true);
            plan.add(user_holding_lp, pair.token_program, true);
        }
        Message::AddLiquidity {
            user_holding_a,
            user_holding_b,
            user_holding_lp,
            ..
        } => {
            plan.add(pair.lp_definition, pair.token_program, false);
            plan.add(user_holding_a, pair.token_program, true);
            plan.add(user_holding_b, pair.token_program, true);
            plan.add(user_holding_lp, pair.token_program, false);
        }
        Message::RemoveLiquidity {
            user_holding_a,
            user_holding_b,
            user_holding_lp,
            ..
        } => {
            plan.add(pair.lp_definition, pair.token_program, false);
            plan.add(user_holding_a, pair.token_program, false);
            plan.add(user_holding_b, pair.token_program, false);
            plan.add(user_holding_lp, pair.token_program, true);
        }
        Message::SwapExactInput {
            user_input_holding,
            user_output_holding,
            ..
        }
        | Message::SwapExactOutput {
            user_input_holding,
            user_output_holding,
            ..
        } => {
            plan.add(user_input_holding, pair.token_program, true);
            plan.add(user_output_holding, pair.token_program, false);
            for token in [pair.token_a, pair.token_b] {
                plan.add(
                    compute_protocol_fee_pda(amm, pair.config, token),
                    pair.token_program,
                    false,
                );
            }
        }
        Message::CreatePriceAccounts { window_duration } => {
            let oracle = pair.twap_oracle_program;
            let tick = pair.current_tick;
            let observations = compute_price_observations_pda(oracle, tick, window_duration);
            let price = compute_oracle_price_account_pda(oracle, tick, window_duration);
            plan.add(observations, oracle, false);
            plan.add(price, oracle, false);
            window_actors = Some(json!({
                "programId": account_id_hex(oracle),
                "accountIds": [account_id_hex(observations), account_id_hex(price)],
            }));
        }
        Message::SyncReserves => {}
        _ => return Err("unsupported pool message".into()),
    }
    plan.add(pair.token_a, pair.token_program, false);
    plan.add(pair.token_b, pair.token_program, false);
    if !creates_pool {
        let clock = clock_core::clock_actor();
        plan.add(clock.account_id, clock.program_account_id, false);
    }
    let mut response = plan.response(program, bytes);
    if creates_pool {
        response["poolId"] = json!(account_id_hex(pair.pool));
    }
    if let Some(actors) = window_actors {
        response["windowActors"] = actors;
    }
    Ok(response)
}

pub(super) fn admin_plan(
    program: &str,
    config_id: AccountId,
    config: &AmmConfig,
    message: Message,
) -> Result<Value, String> {
    let amm = parse_program_id(program)?;
    let bytes = borsh::to_vec(&message).map_err(|e| e.to_string())?;
    let mut plan = Plan::default();
    plan.add(config.authority, amm, true);
    plan.add(config_id, amm, false);
    if let Message::WithdrawProtocolFees {
        token, destination, ..
    } = message
    {
        plan.add(
            compute_protocol_fee_pda(amm, config_id, token),
            config.token_program_id,
            false,
        );
        plan.add(destination, config.token_program_id, false);
    }
    Ok(plan.response(program, bytes))
}
