use lee_core::account::{AccountId, Actor};
use serde::Deserialize;

use crate::api::StablecoinApiError;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AccountRead {
    pub id: String,
    pub status: String,
    #[serde(default)]
    pub account: Option<WalletAccount>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct WalletAccount {
    /// A public account can exist without any state for the selected program.
    pub exists: Option<bool>,
    pub nonce: String,
    pub actor_states: Vec<WalletActorState>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct WalletActorState {
    pub program: String,
    pub data: String,
}

impl AccountRead {
    pub(crate) fn account_exists(&self) -> bool {
        self.account.as_ref().is_some_and(|account| {
            // Older snapshots represented missing accounts with the default account.
            account.exists.unwrap_or_else(|| {
                account.nonce != "0" || account.actor_states.iter().any(|s| !s.data.is_empty())
            })
        })
    }

    pub(crate) fn state(&self, actor: Actor) -> Result<Vec<u8>, StablecoinApiError> {
        let failed = || StablecoinApiError::new("account_read_failed");
        if self.status != "ok" || self.id != account_id_hex(actor.account_id) {
            return Err(failed());
        }
        let account = self.account.as_ref().ok_or_else(failed)?;
        let program = account_id_hex(actor.program_account_id);
        match account
            .actor_states
            .iter()
            .find(|entry| entry.program == program)
        {
            Some(entry) => hex::decode(&entry.data).map_err(|_| failed()),
            None => Ok(Vec::new()),
        }
    }
}

pub(crate) fn parse_hex_32(value: &str, label: &str) -> Result<[u8; 32], String> {
    if value.len() != 64
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(format!(
            "{label} must be 64 lowercase hexadecimal characters"
        ));
    }

    let mut bytes = [0_u8; 32];
    hex::decode_to_slice(value, &mut bytes).map_err(|error| format!("invalid {label}: {error}"))?;
    Ok(bytes)
}

pub(crate) fn parse_program_id(value: &str) -> Result<AccountId, String> {
    Ok(AccountId::new(parse_hex_32(value, "program id")?))
}

pub(crate) fn account_id_from_hex(value: &str, label: &str) -> Result<AccountId, String> {
    Ok(AccountId::new(parse_hex_32(value, label)?))
}

pub(crate) fn account_id_hex(account_id: AccountId) -> String {
    hex::encode(account_id.into_value())
}
