use std::{env, fs::File, io::BufReader, path::PathBuf, time::Duration};

use lee_core::account::Account;
use reqwest::{
    blocking::{Client, RequestBuilder},
    header::{HeaderValue, AUTHORIZATION},
    redirect::Policy,
    Url,
};
use serde::Deserialize;
use serde_json::{json, value::RawValue};

use crate::{
    account::{account_id_from_hex, account_id_hex},
    api::{StablecoinApiError, StablecoinResult},
};

const READ_FAILED: StablecoinApiError = StablecoinApiError::new("account_read_failed");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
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

#[derive(Deserialize)]
struct WalletConfig {
    sequencer: SequencerConfig,
}

#[derive(Deserialize)]
struct SequencerConfig {
    sequencer_addr: String,
    basic_auth: Option<BasicAuth>,
}

#[derive(Deserialize)]
struct BasicAuth {
    username: String,
    password: Option<String>,
}

fn wallet_config() -> Option<WalletConfig> {
    let path = env::var_os("STABLECOIN_WALLET_CONFIG")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            let home = env::var_os("LEE_WALLET_HOME_DIR")
                .filter(|path| !path.is_empty())
                .map(PathBuf::from)
                .or_else(|| env::home_dir().map(|home| home.join(".lee").join("wallet")))?;
            Some(home.join("wallet_config.json"))
        })?;
    serde_json::from_reader(BufReader::new(File::open(path).ok()?)).ok()
}

fn account_query(
    client: &Client,
    mut endpoint: Url,
    wallet: Option<WalletConfig>,
) -> Result<RequestBuilder, StablecoinApiError> {
    let explicit = wallet
        .map(|wallet| wallet.sequencer)
        .filter(|config| Url::parse(&config.sequencer_addr).ok().as_ref() == Some(&endpoint))
        .and_then(|config| config.basic_auth);
    // The wallet encodes URL credentials as written, without percent decoding.
    let inline = endpoint
        .password()
        .map(|pwd| (endpoint.username().to_owned(), pwd.to_owned()));
    endpoint.set_password(None).map_err(|()| READ_FAILED)?;
    endpoint.set_username("").map_err(|()| READ_FAILED)?;
    let query = client.post(endpoint);
    let Some(auth) = explicit else {
        return Ok(match inline {
            Some((user, pwd)) => query.basic_auth(user, Some(pwd)),
            None => query,
        });
    };
    // WalletCore::client_from_config gives the explicit header priority.
    let mut value = format!("Basic {}", auth.username);
    if let Some(password) = auth.password {
        value.push(':');
        value.push_str(&password);
    }
    let mut header = HeaderValue::from_str(&value).map_err(|_| READ_FAILED)?;
    header.set_sensitive(true);
    Ok(query.header(AUTHORIZATION, header))
}

fn snapshot(response: AccountResponse) -> StablecoinResult {
    if response.jsonrpc != "2.0" || response.id != 1 {
        return Err(READ_FAILED);
    }
    // An explicit null is the sequencer's answer for an account that does not exist.
    // Keep u128 nonces intact by deserializing the raw result directly into Account.
    let Some(account) =
        serde_json::from_str::<Option<Account>>(response.result.get()).map_err(|_| READ_FAILED)?
    else {
        return Ok(json!({"exists": false, "nonce": "0", "actor_states": []}));
    };
    let actors: Vec<_> = account
        .data
        .actor_states
        .iter()
        .map(|(program, data)| {
            json!({"program": account_id_hex(*program), "data": hex::encode(data.as_ref())})
        })
        .collect();
    Ok(json!({"exists": true, "nonce": account.nonce.0.to_string(), "actor_states": actors}))
}

/// Used only when the wallet's public-account call returns an ambiguous empty reply.
pub(crate) fn read_public_account(request: PublicAccountRequest) -> StablecoinResult {
    read_account(request, wallet_config())
}

fn read_account(request: PublicAccountRequest, config: Option<WalletConfig>) -> StablecoinResult {
    let account = account_id_from_hex(&request.id, "account id")
        .map_err(|_| StablecoinApiError::new("invalid_account_id"))?;
    let endpoint = Url::parse(&request.sequencer).map_err(|_| READ_FAILED)?;
    let client = Client::builder()
        .timeout(Duration::from_secs(5))
        .redirect(Policy::none())
        .build()
        .map_err(|_| READ_FAILED)?;
    let payload = json!({"jsonrpc": "2.0", "id": 1, "method": "getAccount", "params": [account]});
    let response = account_query(&client, endpoint, config)?
        .json(&payload)
        .send()
        .map_err(|_| READ_FAILED)?;
    if !response.status().is_success() {
        return Err(READ_FAILED);
    }
    let result = response
        .json::<AccountResponse>()
        .map_err(|_| READ_FAILED)?;
    snapshot(result)
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead as _, Read as _, Write as _},
        net::TcpListener,
        thread,
    };

    use serde_json::Value;

    use super::*;

    fn config(endpoint: &str) -> WalletConfig {
        serde_json::from_value(json!({
            "sequencer": {
                "sequencer_addr": endpoint,
                "basic_auth": {"username": "test", "password": "secret"}
            }
        }))
        .unwrap()
    }

    #[test]
    fn credentials_require_the_same_sequencer_url() {
        let configured = "https://sample.invalid/api?zone=one";
        let canonical = Url::parse("https://SAMPLE.invalid:443/api?zone=one").unwrap();
        let client = Client::new();
        let request = |url, cfg| {
            account_query(&client, url, cfg).and_then(|req| req.build().map_err(|_| READ_FAILED))
        };
        let matched = request(canonical, Some(config(configured))).unwrap();
        assert_eq!(matched.headers()[AUTHORIZATION], "Basic test:secret");
        let login = "https://user:pass@sample.invalid/api";
        let inline = request(Url::parse(login).unwrap(), None).unwrap();
        assert_eq!(inline.headers()[AUTHORIZATION], "Basic dXNlcjpwYXNz");
        let escaped = Url::parse("https://u:p%40q@sample.invalid/api").unwrap();
        let escaped = request(escaped, None).unwrap();
        assert_eq!(escaped.headers()[AUTHORIZATION], "Basic dTpwJTQwcQ==");
        assert!(escaped.url().password().is_none());

        let user_only = Url::parse("https://user@sample.invalid/api").unwrap();
        let user_only = request(user_only, None).unwrap();
        assert!(!user_only.headers().contains_key(AUTHORIZATION));
        assert!(user_only.url().username().is_empty());

        let explicit = request(Url::parse(login).unwrap(), Some(config(login))).unwrap();
        assert_eq!(explicit.headers().get_all(AUTHORIZATION).iter().count(), 1);
        assert_eq!(explicit.headers()[AUTHORIZATION], "Basic test:secret");
        for other in [
            "http://sample.invalid/api?zone=one",
            "https://else.invalid/api?zone=one",
            "https://sample.invalid:8443/api?zone=one",
            "https://sample.invalid/other?zone=one",
            "https://sample.invalid/api?zone=two",
        ] {
            let other = request(Url::parse(other).unwrap(), Some(config(configured))).unwrap();
            assert!(!other.headers().contains_key(AUTHORIZATION));
        }
    }

    #[test]
    fn retries_ambiguous_wallet_reads_with_the_wallets_authentication() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let endpoint = format!("{base}/wallet");
        let request = |url: &str| PublicAccountRequest {
            id: "01".repeat(32),
            sequencer: url.to_owned(),
        };
        let server = thread::spawn(move || {
            let missing = r#"{"jsonrpc":"2.0","id":1,"result":null}"#;
            for (path, auth, status, location) in [
                ("/wallet", true, "200 OK", ""),
                ("/wallet", true, "401 Unauthorized", ""),
                ("/other", false, "401 Unauthorized", ""),
                (
                    "/wallet",
                    true,
                    "307 Temporary Redirect",
                    "Location: /other\r\n",
                ),
                ("/open", false, "200 OK", ""),
            ] {
                let (mut socket, _) = listener.accept().unwrap();
                let mut input = BufReader::new(&socket);
                let mut line = String::new();
                input.read_line(&mut line).unwrap();
                assert_eq!(line.trim_end(), format!("POST {path} HTTP/1.1"));
                let mut authorization = None;
                let mut length = 0;
                for header in input.by_ref().lines().map(Result::unwrap) {
                    if header.is_empty() {
                        break;
                    }
                    let (name, value) = header.split_once(':').unwrap();
                    if name.eq_ignore_ascii_case("authorization") {
                        authorization = Some(value.trim().to_owned());
                    } else if name.eq_ignore_ascii_case("content-length") {
                        length = value.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                input.read_exact(&mut body).unwrap();
                assert_eq!(
                    serde_json::from_slice::<Value>(&body).unwrap()["method"],
                    "getAccount"
                );
                assert_eq!(
                    authorization.as_deref(),
                    auth.then_some("Basic test:secret")
                );
                write!(
                    socket,
                    "HTTP/1.1 {status}\r\n{location}Connection: close\r\nContent-Length: {}\r\n\r\n{missing}",
                    missing.len()
                ).unwrap();
            }
        });
        let empty = json!({"exists":false,"nonce":"0","actor_states":[]});
        assert_eq!(
            read_account(request(&endpoint), Some(config(&endpoint))).unwrap(),
            empty
        );
        let failure = StablecoinApiError::new("account_read_failed");
        assert_eq!(
            read_account(request(&endpoint), Some(config(&endpoint))),
            Err(failure.clone())
        );
        assert_eq!(
            read_account(request(&format!("{base}/other")), Some(config(&endpoint))),
            Err(failure.clone())
        );
        assert_eq!(
            read_account(request(&endpoint), Some(config(&endpoint))),
            Err(failure)
        );
        assert_eq!(
            read_account(request(&format!("{base}/open")), None).unwrap(),
            empty
        );
        server.join().unwrap();
    }

    #[test]
    fn only_a_successful_null_reply_can_represent_a_missing_account() {
        let response = serde_json::from_str(r#"{"jsonrpc":"2.0","id":1,"result":null}"#).unwrap();
        assert_eq!(
            snapshot(response).unwrap(),
            json!({"exists":false,"nonce":"0","actor_states":[]})
        );
        let present = serde_json::from_str(
            r#"{"jsonrpc":"2.0","id":1,"result":{"nonce":0,"data":{"actor_states":{}}}}"#,
        )
        .unwrap();
        assert_eq!(snapshot(present).unwrap()["exists"], true);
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
