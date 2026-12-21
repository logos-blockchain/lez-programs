# Oracle core module

`oracle_module` is a headless Logos `core` module for the LEZ TWAP oracle
(`programs/twap_oracle`, runbook steps in [`docs/testnet-runbook.md`](../../docs/testnet-runbook.md)).
It has no UI. Basecamp UI modules and `logoscore` use the same generated API. It is built
like the NFT module ([`modules/nft`](../nft/README.md)).

The module reads a feed's state and sends the messages a wallet can send: a key source
creating its feed, opening windows and reporting its price, and anyone recording and
publishing for any feed.

## The model

A **price source** reports a spot price to its **current-tick** actor, which holds the
price's tick and when it last changed. Per **window** (a TWAP duration in milliseconds,
at least 2048) the source has an **observations** actor, a ring buffer of 2048 samples
of the tick, and a **price** actor, which holds the window's published TWAP in LEZ's
standard price shape (`base` priced in `quote`, Q64.64, with its timestamp).

A source is one of two kinds:

- a **key**: a public account that signs. Its current-tick actor lives on its own
  account, and only it creates the feed, opens windows and reports prices;
- a **program's actor**, such as an AMM pool. Its current-tick actor is that program's
  PDA, and the program itself sends the source's messages, as part of its own
  operations.

Anyone, on any feed, sends `RecordTick` (sample the current tick into a window, at most
once per `window / 2048`) and `PublishPrice` (publish the window's TWAP up to now, once
it has two observations). Both read LEZ's clock. Nothing records or publishes on its own:
a keeper calls them.

## Architecture

```text
Basecamp UI / logoscore
          |
     oracle_module      Qt-free C++ transport/orchestration
       /       \
 oracle_ffi    lez_core
 Rust codecs   shared wallet reads, account listing, transaction submission
 and planners
```

`oracle_ffi` derives a feed's accounts, decodes the oracle's actor state on them, and
builds `twap_oracle_core::Message` values. Each plan is an actor-model transaction for
`lez_core`'s `send_generic_public_transaction`: the actors it names (the oracle's, and
the clock's for every message but a creation), which one receives the message (the
current-tick actor), which sign (the key, for its own messages), and the Borsh message.
Each plan first checks the feed's accounts against the reads it is given, so a message
the program would refuse comes back as an error code instead.

The module reuses the host-loaded `lez_core` instance. It never opens a second wallet
and never creates account keys.

## API

Every method takes one request map and returns a map. Account ids are base58 or hex;
numbers are decimal strings: prices Q64.64 (`18446744073709551616` is 1.0, quote per
base), times and windows milliseconds. Success starts with
`{ "status": "ok", "error": "" }`; failure is `{ "status": "error", "error": "<code>" }`.

A feed is `priceSourceId`, plus `priceSourceProgramId` for a program's actor (omit it
for a key), plus `windowDurationMs` where a window is meant.

### Configuration and reads

| Method | Request | Result |
| --- | --- | --- |
| `setOracleProgramId` | `oracleProgramId` | selects the deployed oracle; `""` restores `TWAP_ORACLE_PROGRAM_ID` |
| `programInfo` | none | `programId`, `programIdHex`, `imageIdHex` (empty without a binary) |
| `feedAddresses` | a feed | `currentTickAccountId`, and with a window `priceObservationsId` and `priceAccountId`, each also as `...Hex` |
| `feedState` | a feed | the addresses, and `currentTick`, `observations` and `price` (with a window), each `null` when the account has no oracle state |

`feedAddresses` only derives. `feedState` reads:

- `currentTick`: `source` (`kind` `key` or `program`, its `accountId`, and `programId`
  for a program), `tick`, `lastUpdatedMs` (0 until the first update);
- `observations`: `windowDurationMs`, `totalEntries`, `lastRecordedTick`,
  `newestTimestampMs` and `newestTickCumulative` (`null` while the buffer is empty);
- `price`: `baseAssetId`, `quoteAssetId`, `price`, `priceFractionalBits` (64),
  `timestampMs`, `sourceId`, `confidenceInterval` (0: the TWAP gives none).

An address holding another kind of oracle state is `invalid_account_data`.

### Transactions

Every transaction also takes `feePayerId`: a funded wallet account that pays the fee,
either a signer or another wallet account, which co-signs for the fee alone: its actors in
the transaction gain no authority, so a key source can pay for its own `recordTick` and
`publishPrice`. A missing or malformed id is `invalid_fee_payer`. Success adds `transactionId` and the feed's addresses.

| Method | Request | Signs | Requires |
| --- | --- | --- | --- |
| `createCurrentTickAccount` | `priceSourceId`, `initialPrice` | the key | no current tick yet |
| `createPriceAccounts` | `priceSourceId`, `windowDurationMs`, `baseAssetId`, `quoteAssetId` | the key | the current tick; the window not opened yet |
| `updateCurrentTick` | `priceSourceId`, `price` | the key | the current tick |
| `recordTick` | a feed with a window | nobody | the current tick and the window's observations |
| `publishPrice` | a feed with a window | nobody | the current tick and the window's observations and price |

- The first three are a key's own messages: the wallet must hold the key's public
  account (`source_not_signable`), and `priceSourceProgramId` is `bad_request`.
- An account in the wrong state is `already_initialized` or `account_not_initialized`;
  a key's account holding another source's current tick is `price_source_mismatch`.
- A record inside a sampling interval, or a publish before two observations, is sent and
  changes nothing. A transaction id means the sequencer took the transaction; read the
  feed with `feedState` to see what it did.
- The wallet simulates every send and refuses one that would revert: that is
  `transaction_refused`, with `reason`, the wallet's error. A transport failure, or a
  wallet reply without a boolean `success` or, on success, a transaction hash, is
  `wallet_submission_failed`.

### Errors

| Category | Codes |
| --- | --- |
| Request | `bad_request` (a missing or non-string field), `invalid_account_id`, `invalid_numeric_value`, `invalid_window`, `duplicate_account_id` |
| Configuration | `config_missing`, `invalid_program_id`, `invalid_program_binary`, `program_binary_mismatch` |
| Reads | `account_read_failed`, `invalid_account_data` |
| Feed state | `already_initialized`, `account_not_initialized`, `price_source_mismatch` |
| Authority | `source_not_signable`, `invalid_fee_payer` |
| Submission | `transaction_refused`, `wallet_submission_failed` |
| Anything else | `backend_error` |

`lez_core` returns nothing both for an account the sequencer doesn't know and for a read
that fails. The module then reads the account's balance, which the sequencer answers (0)
for an unknown account: an answer means no oracle state there, none means
`account_read_failed`. A read that fails in transport, or a malformed account reply, is
`account_read_failed` too.

## Build and test

From the repository root; the root flake supplies `oracle_ffi`:

```bash
RISC0_DEV_MODE=1 cargo test -p oracle_ffi
RISC0_DEV_MODE=1 cargo test -p integration_tests --test oracle_ffi   # plans through the guest
nix build .#oracle-module-tests -L                                    # C++ adapter and helper tests
nix build .#oracle-module -L
```

New files must be tracked (or `git add -N`) for the flake to see them.

`tests/e2e/oracle-module.sh` drives the module and `lez_core` through a headless
`logoscore` daemon against a real sequencer, one of the e2e suites (`e2e/README.md`).
It builds `logosctl` and both modules through nix; CI runs it as
`E2E → logoscore → oracle_module`:

```bash
LEZ_DIR=<logos-execution-zone checkout> make e2e SUITES=oracle-module
```

## Runtime configuration

Set `TWAP_ORACLE_PROGRAM_ID` (the deployed program's header account, base58 or hex) on
the process hosting the module, or select one with `setOracleProgramId`. Optionally add
`TWAP_ORACLE_PROGRAM_BIN`: the module then requires the bytecode deployed there to be
that binary, behind an immutable header, and reports its ImageID as `imageIdHex`. A
mutable header could be updated to other bytecode at the same address, so it doesn't
count. Without a program id (a binary alone included) the module is unconfigured
(`config_missing`). An unreadable binary is `invalid_program_binary`; one that doesn't
match or sits behind a mutable header is `program_binary_mismatch`; a failed header read
is `backend_error`. `ORACLE_DEBUG=1` emits adapter diagnostics to the module's stderr.

A manual session with `logosctl` (from `github:logos-co/logos-logoscore-cli`, which
loads the dev `oracle-module-install` / `lez_core#install` variants). `json:` passes a
request map:

```bash
TWAP_ORACLE_PROGRAM_ID=<header account> logosctl --config-dir <dir> -D -d
logosctl --config-dir <dir> module load lez_core      # dependency first
logosctl --config-dir <dir> module load oracle_module
# true: the sequencer is external, reached over RPC
logosctl --config-dir <dir> call lez_core open <wallet_config.json> <storage.json> <password> true
logosctl --config-dir <dir> call oracle_module feedState \
  'json:{"priceSourceId":"<source>","windowDurationMs":"86400000"}'
logosctl --config-dir <dir> call oracle_module createCurrentTickAccount \
  'json:{"priceSourceId":"<source>","initialPrice":"18446744073709551616","feePayerId":"<payer>"}'
logosctl --config-dir <dir> call oracle_module createPriceAccounts \
  'json:{"priceSourceId":"<source>","windowDurationMs":"86400000","baseAssetId":"<base>","quoteAssetId":"<quote>","feePayerId":"<payer>"}'
logosctl --config-dir <dir> call oracle_module recordTick \
  'json:{"priceSourceId":"<source>","windowDurationMs":"86400000","feePayerId":"<payer>"}'
```

For an AMM pool's feed, add `"priceSourceProgramId":"<amm program>"` to `feedState`,
`recordTick` and `publishPrice`.

## Current limitations

- Public wallet accounts only.
- A program source's own messages (creating its feed, opening windows, updating its
  price) come from its program; the module only keeps such a feed.
- No scheduling: applications decide when to record and publish, and which feed to read.
- On-chain state can change between the module's checks and inclusion; the oracle
  program remains the final authority.
