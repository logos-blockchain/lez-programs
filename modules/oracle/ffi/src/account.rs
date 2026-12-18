use lee_core::account::AccountId;
use serde::Deserialize;

/// One account read, as the module passes it on from `lez_core`'s `get_account_public`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AccountRead {
    pub id: String,
    /// `ok`; `not_found` when `lez_core` returned nothing, which is how it reports an account
    /// the sequencer doesn't know; anything else is a failed read.
    pub status: String,
    #[serde(default)]
    pub account: Option<WalletAccount>,
}

/// A public account as `lez_core` returns it: a nonce and one state per program.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WalletAccount {
    /// Decimal.
    pub nonce: String,
    #[serde(default)]
    pub actor_states: Vec<ActorStateEntry>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ActorStateEntry {
    /// The program's account id, 64 lowercase hex characters.
    pub program: String,
    /// The program's state on this account, lowercase hex; empty for none.
    pub data: String,
}

/// Why an account read can't be decoded.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ReadError {
    /// The module could not read the account.
    Failed,
    /// The read is malformed.
    Malformed,
}

pub(crate) fn parse_hex_32(value: &str) -> Option<[u8; 32]> {
    if value.len() != 64 || !is_lower_hex(value) {
        return None;
    }
    let mut bytes = [0_u8; 32];
    hex::decode_to_slice(value, &mut bytes).ok()?;
    Some(bytes)
}

fn is_lower_hex(value: &str) -> bool {
    value
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub(crate) fn account_id_from_hex(value: &str) -> Option<AccountId> {
    parse_hex_32(value).map(AccountId::new)
}

pub(crate) fn account_id_hex(account_id: AccountId) -> String {
    hex::encode(account_id.into_value())
}

/// The account's id and its state under `program`, `None` when it has none.
///
/// An empty state is no state: LEZ treats both as "nothing here yet".
pub(crate) fn program_state(
    read: &AccountRead,
    program: AccountId,
) -> Result<(AccountId, Option<Vec<u8>>), ReadError> {
    let account_id = account_id_from_hex(&read.id).ok_or(ReadError::Malformed)?;
    match read.status.as_str() {
        "ok" => {}
        "not_found" => return Ok((account_id, None)),
        _ => return Err(ReadError::Failed),
    }
    let account = read.account.as_ref().ok_or(ReadError::Malformed)?;
    account
        .nonce
        .parse::<u128>()
        .map_err(|_| ReadError::Malformed)?;

    let mut state = None;
    for entry in &account.actor_states {
        let entry_program = account_id_from_hex(&entry.program).ok_or(ReadError::Malformed)?;
        if entry.data.len() % 2 != 0 || !is_lower_hex(&entry.data) {
            return Err(ReadError::Malformed);
        }
        if entry_program != program {
            continue;
        }
        if state.is_some() {
            return Err(ReadError::Malformed);
        }
        state = Some(hex::decode(&entry.data).map_err(|_| ReadError::Malformed)?);
    }
    Ok((account_id, state.filter(|bytes| !bytes.is_empty())))
}

#[cfg(test)]
pub(crate) fn account_read(id: AccountId, states: &[(AccountId, &[u8])]) -> AccountRead {
    AccountRead {
        id: account_id_hex(id),
        status: String::from("ok"),
        account: Some(WalletAccount {
            nonce: String::from("0"),
            actor_states: states
                .iter()
                .map(|(program, data)| ActorStateEntry {
                    program: account_id_hex(*program),
                    data: hex::encode(data),
                })
                .collect(),
        }),
    }
}
