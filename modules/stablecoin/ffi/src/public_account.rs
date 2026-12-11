use std::time::Duration;

use lee_core::account::Account;
use reqwest::{blocking::Client, redirect::Policy};
use serde::Deserialize;
use serde_json::{json, value::RawValue, Value};

use crate::{
    account::{account_id_from_hex, account_id_hex},
    api::{StablecoinApiError, StablecoinResult},
};

#[derive(Deserialize)]
pub(crate) struct PublicAccountRequest {
    id: String,
    sequencer: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AccountResponse {
    jsonrpc: String,
    id: u32,
    result: Box<RawValue>,
}

fn snapshot(response: AccountResponse) -> Result<Value, String> {
    if response.jsonrpc != "2.0" || response.id != 1 {
        return Err(String::from("account_read_failed"));
    }
    // An explicit null is the sequencer's answer for an account that does not exist.
    // Keep u128 nonces intact by deserializing the raw result directly into Account.
    let account = serde_json::from_str::<Option<Account>>(response.result.get())
        .map_err(|_| String::from("account_read_failed"))?
        .unwrap_or_default();
    let actors: Vec<_> = account
        .data
        .actor_states
        .iter()
        .map(|(program, data)| {
            json!({"program": account_id_hex(*program), "data": hex::encode(data.as_ref())})
        })
        .collect();
    Ok(json!({"nonce": account.nonce.0.to_string(), "actor_states": actors}))
}

/// Used only when the wallet's public-account call returns an ambiguous empty reply.
pub(crate) fn read_public_account(request: PublicAccountRequest) -> StablecoinResult {
    let account = account_id_from_hex(&request.id, "account id")
        .map_err(|_| StablecoinApiError::new("invalid_account_id"))?;
    let failed = |_| StablecoinApiError::new("account_read_failed");
    let response = Client::builder()
        .timeout(Duration::from_secs(5))
        .redirect(Policy::none())
        .build()
        .map_err(failed)?
        .post(request.sequencer)
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "getAccount", "params": [account]}))
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .and_then(|response| response.json::<AccountResponse>())
        .map_err(failed)?;
    snapshot(response).map_err(|_| StablecoinApiError::new("account_read_failed"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_successful_null_reply_can_represent_a_missing_account() {
        let response = serde_json::from_str(r#"{"jsonrpc":"2.0","id":1,"result":null}"#).unwrap();
        assert_eq!(
            snapshot(response).unwrap(),
            json!({"nonce":"0","actor_states":[]})
        );
        for failure in [
            r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"unavailable"}}"#,
            r#"{"jsonrpc":"2.0","id":1}"#,
        ] {
            assert!(serde_json::from_str::<AccountResponse>(failure).is_err());
        }
    }

    #[test]
    fn preserves_large_nonces_from_existing_accounts() {
        let response = serde_json::from_str(
            r#"{"jsonrpc":"2.0","id":1,"result":{"nonce":340282366920938463463374607431768211455,"data":{"actor_states":{}}}}"#,
        ).unwrap();
        assert_eq!(
            snapshot(response).unwrap()["nonce"],
            "340282366920938463463374607431768211455"
        );
    }
}
