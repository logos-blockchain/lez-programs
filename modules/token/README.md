# Token core module

`token_module` is a headless Logos `core` module for the LEZ Token Program. It
has no UI. Basecamp UI modules and `logoscore` use the same generated API.

The module covers every Token Program message: fixed or mintable fungible
definitions, holding initialization, transfers, minting, burning, and authority
changes. It also decodes token definitions and holdings. NFTs are a separate
program (`programs/nft`) with its own module, [`modules/nft`](../nft/README.md).

## Architecture

```text
Basecamp UI / logoscore
          |
     token_module       Qt-free C++ transport/orchestration
       /      \
token_ffi      lez_core
Rust codecs    shared wallet reads, account listing, transaction submission
and planners
```

`token_ffi` builds `token_core::Message` values and Borsh-encodes them. Each plan
is an actor-model transaction for `lez_core`'s `send_generic_public_transaction`:
the accounts it names, which one receives the message (the root), which sign,
and the program of each actor, always the Token Program. It also decodes the
token program's actor state on an account.

The module reuses the host-loaded `lez_core` instance. It never
opens a second wallet and never creates account keys. Callers create fresh
public accounts through the wallet module, then pass their IDs to Token
operations.

## API

Every method returns a map. Success starts with:

```json
{ "status": "ok", "error": "" }
```

Failure is:

```json
{ "status": "error", "error": "<stable_code>" }
```

Mutating success adds `transactionId`. The wallet simulates every send and
refuses one that would revert; that comes back as `transaction_refused` with a
`reason`, the wallet's error. `lez_core` passes on only what the wallet FFI
reports, which is often just an error code.

### Read and discovery

| Method | Arguments | Result payload |
| --- | --- | --- |
| `programInfo` | none | Token Program ID in base58 and hex, `networkFingerprint` (the program ID hex), plus the binary's `imageIdHex` when one is configured |
| `inspectDefinition` | definition ID | decoded definition: name, supply, mint authority |
| `inspectHolding` | holding ID | decoded holding: definition, balance |
| `walletTokenAccounts` | none | every wallet account with token state that decodes |

Read results expose operator-facing base58 IDs and matching lowercase `*Hex`
fields. Raw supplies and balances are decimal strings. An account the sequencer
doesn't know is `account_read_failed`, before any token check. An account that
exists without token state is `token_program_mismatch`; undecodable state is
`invalid_account_data`.

There is no global token registry. Explicit inspect methods can read any public
account. `walletTokenAccounts` discovers only accounts present in the connected
wallet.

### Definition creation

| Method | Arguments |
| --- | --- |
| `createFungible` | definition target, holding target, name, total supply raw, mint authority, fee payer |

The name is 1 to 64 bytes of UTF-8 (`invalid_name`).

Mint-authority values:

- `none` creates a permanently fixed supply;
- `self` uses the definition account itself;
- an account ID assigns an external authority.

Every operation that submits a transaction takes the fee payer as its last
argument: a funded public account in the connected wallet. LEZ charges public
transactions, and the accounts a create flow signs with are fresh and unfunded,
so the payer is never inferred. It may be one of the signers or a separate
wallet account; a non-signing participant is rejected with `invalid_fee_payer`.

### Holding and supply operations

| Method | Arguments | Notes |
| --- | --- | --- |
| `initializeHolding` | definition, holding target, fee payer | creates a zero holding; the target signs |
| `transfer` | sender holding, recipient holding, amount raw, fee payer | the recipient must hold the same token |
| `burn` | definition, holding, amount raw, fee payer | lowers the supply |
| `mint` | definition, holding, amount raw, fee payer | self authority: the definition signs |
| `mintWithAuthority` | definition, holding, current authority, amount raw, fee payer | external authority: it signs |
| `setAuthority` | definition, new authority, fee payer | self-authority path |
| `setAuthorityWithAuthority` | definition, current authority, new authority, fee payer | external-authority path |

A transaction never names the same account twice (`duplicate_account_id`): no
self-transfer, and an authority that is the definition uses the self-authority
methods. An external authority that holds the token may mint into its own
holding: the transaction names that account once, signing. A malformed,
wrong-length or all-zero authority ID is `invalid_authority`.

`new authority` accepts the same `none`, `self`, or account-ID values as
definition creation. Revocation with `none` is permanent.

## Account ID and amount conventions

Account inputs accept base58 or 64 hexadecimal characters. Hex is normalized
to lowercase.

Raw `u128` arguments are exposed as JSON-compatible values:

- small values may be passed as bare integers, for example `1000`;
- large values must be passed to `logoscore` as quote-wrapped decimal strings,
  for example `'"12345678901234567890123456"'`.

The CLI converts large bare numbers to floating point. The module rejects all
floats instead of submitting a rounded amount. A UI should always pass raw
amounts as decimal strings.

## Account workflow

Creation and initialization targets must be public wallet accounts without
token state: `account_not_owned` otherwise, or `account_not_empty`. Other
programs' state on the same account doesn't matter. Create one before calling
the token method:

```bash
logoscore call lez_core create_account_public --json
```

A transfer or mint recipient must already be a holding of the same token, so
initialize it first (`initializeHolding`). The module checks before sending:
`recipient_not_initialized`, or `recipient_definition_mismatch` when it holds
another token. Without that check, the chain refuses a never-used recipient
before the Token Program even runs.

`lez_core` returns nothing for an account the sequencer doesn't know, and also
when a read fails, so the module can't tell the two apart. What that means depends
on the method:

- `inspectDefinition` and `inspectHolding` fail with `account_read_failed`.
- `walletTokenAccounts` skips the account.
- Operation checks treat it as an account without state: a creation or
  initialization target counts as fresh, a recipient as `recipient_not_initialized`,
  a sender as `invalid_holding_data`.

A transport failure or a malformed account reply is `backend_error` everywhere.

## Build and test

Build from repository root; the root flake supplies `token_ffi`:

```bash
RISC0_DEV_MODE=1 cargo +1.94.0 test -p token_ffi
RISC0_SKIP_BUILD=1 cargo +1.94.0 clippy -p token_ffi --all-targets -- -D warnings
nix build path:.#token_ffi -L
nix build path:.#token-module -L
```

`path:.` is useful while new files are untracked. After files are tracked,
`nix build .#token-module` is equivalent.

`tests/e2e/token-module.sh` drives the module and `lez_core` through a headless
`logoscore` daemon against a real sequencer, one of the e2e suites (`e2e/README.md`).
It builds `logosctl` and both modules through nix; CI runs it as `E2E → logoscore → token_module`:

```bash
LEZ_DIR=<logos-execution-zone checkout> make e2e SUITES=token-module
```

## Runtime configuration

Set `TOKEN_PROGRAM_ID` on the process hosting the module. Optionally add
`TOKEN_PROGRAM_BIN` to check that the deployed program runs the binary you
expect:

```bash
# The deployed Token Program ID (base58 or 64-character hex).
TOKEN_PROGRAM_ID=F8sGbDbjcxvJHpUQJcArEaY7EbLMVmqZgRm3fXPw3jb3 \
  logoscore -D -m ./modules

# Also verify the deployed bytecode against the exact deployable binary.
TOKEN_PROGRAM_ID=F8sGbDbjcxvJHpUQJcArEaY7EbLMVmqZgRm3fXPw3jb3 \
TOKEN_PROGRAM_BIN=/absolute/path/to/token.bin logoscore -D -m ./modules
```

A program lives at the account its `program_loader` header was deployed to,
chosen at deploy time, so only `TOKEN_PROGRAM_ID` can name it. The binary's RISC
Zero image ID identifies bytecode, not an address: when `TOKEN_PROGRAM_BIN` is
set, the module reads the program loader's actor state on `TOKEN_PROGRAM_ID` (a
tagged `ProgramHeader`) and requires its `image_id` to match, behind an immutable
header (`wallet program-loader deploy --immutable`), then reports it as
`imageIdHex`. A mutable header could be updated to other bytecode at the same
address, so it doesn't count. Without `TOKEN_PROGRAM_ID` (a binary alone
included) the module is unconfigured (`config_missing`). An invalid
`TOKEN_PROGRAM_ID`, or a binary that is unreadable, does not match the deployment
or sits behind a mutable header, is `config_invalid`; a failed header read is
`backend_error`.

Set `TOKEN_DEBUG=1` on the daemon to emit safe adapter diagnostics to module
stderr. Debug logging never includes wallet storage or recovery material.

## Headless `logoscore` smoke test

### 1. Build both modules

```bash
# Token module (from the repo root; output under result/lib/).
nix build .#token-module -L
ls result/lib/          # token_module_plugin.dylib  libtoken_ffi.dylib

# The wallet module it depends on — the SAME pin the repo-root flake and
# amm_module use. See apps/amm/README.md for the fuller build notes.
nix build 'github:logos-blockchain/logos-execution-zone-module?rev=c4a403de2e8a9eb5b02e51890090b636740956d3' \
  --out-link result-lez
ls result-lez/lib/      # lez_core_plugin.dylib  libcore_ffi.dylib
```

### 2. Stage a modules directory

Core modules get no `.lgx` from the builder, so stage a directory by hand — one
subdir per module with `manifest.json` + `variant` + the plugin dylib and its
sibling FFI dylib (rpath is `@loader_path`, so the FFI lib must sit beside the
plugin). The daemon discovers modules from this layout:

```
modules/
  token_module/
    token_module_plugin.dylib
    libtoken_ffi.dylib
    variant                     # one line: darwin-arm64-dev
    manifest.json
  lez_core/
    lez_core_plugin.dylib
    libcore_ffi.dylib
    variant
    manifest.json
```

`token_module/manifest.json`:

```json
{
  "name": "token_module", "type": "core", "version": "0.1.0",
  "manifestVersion": "0.2.0", "dependencies": ["lez_core"],
  "main": { "darwin-arm64-dev": "token_module_plugin.dylib" }
}
```

Copy the dylibs into place (`result/lib/*` → `modules/token_module/`,
`result-lez/lib/*` → `modules/lez_core/`) and write each `variant`
as a single line (`darwin-arm64-dev` on arm64 macOS). The
`lez_core/manifest.json` mirrors this with its own name and plugin.

### 3. Start the daemon and load (dependency first)

Set `TOKEN_PROGRAM_ID` (and optionally `TOKEN_PROGRAM_BIN`) **on the daemon**, then load the
dependency before the module:

```bash
TOKEN_PROGRAM_ID=F8sGbDbjcxvJHpUQJcArEaY7EbLMVmqZgRm3fXPw3jb3 \
logoscore -D -m ./modules --persistence-path ./data

logoscore load-module lez_core   # dependency first
logoscore load-module token_module
logoscore module-info token_module --json
logoscore call token_module programInfo --json
logoscore call token_module inspectDefinition deadbeef --json
```

The final call must return `invalid_account_id` without crashing, and
`programInfo` should return the configured ID.

### 4. Chain reads

Open a wallet configured for the target sequencer (`true`: talk to it over RPC rather
than a sequencer `lez_core` started itself), then pass a real account ID:

```bash
logoscore call lez_core open \
  /path/to/wallet_config.json /path/to/storage.json <password> true --json

logoscore call token_module inspectDefinition \
  7b464ff9dd0d3bc07f7e2e0b0667ccd066d85ad12be4c79fc55687a863910aa6 --json
```

That example ID is from a historical v0.2.x deployment. On a v0.4 chain that
doesn't know it, it reads as `account_read_failed`; where it exists without token
state, as `token_program_mismatch`. Use an account from the deployment
`programInfo` names.
Do not run mutating examples on a shared network without explicit operator
authorization.

## Current limitations

- Public wallet accounts only; no private/shielded token flow.
- No NFTs: they are their own program and module (`modules/nft`).
- No token registry, symbol, or decimals model.
- On-chain state can change between a read/preflight and transaction inclusion;
  the Token Program remains final authority.
