# NFT core module

`nft_module` is a headless Logos `core` module for the LEZ NFT Program
(`programs/nft`, runbook in [`docs/nft/README.md`](../../docs/nft/README.md)). It has
no UI. Basecamp UI modules and `logoscore` use the same generated API. It is built like
the token module ([`modules/token`](../token/README.md)); fungible tokens are that
module's.

The module covers every NFT Program message: creating an NFT with its metadata,
holding initialization, printing copies, transfers and burns. It also decodes NFT
definitions, masters and copies.

## The model

An NFT is a **definition** (name, printable supply, metadata: standard `Simple` or
`Expanded`, `uri`, `creators`) plus one **master** holding with the print rights. The
master prints **copies** into other holdings, one at a time; its own unit is not
printable, so a printable supply of N allows N − 1 prints. Nothing adds supply; only
burns lower it.

A holding *holds nothing* when it is a copy that isn't owned or a master with print
balance 0. Every credit, a print or a transfer, needs a holding of the same NFT that
holds nothing. An account has one NFT state per program, so a second NFT needs another
account.

## Architecture

```text
Basecamp UI / logoscore
          |
      nft_module        Qt-free C++ transport/orchestration
       /      \
  nft_ffi      lez_core
Rust codecs    shared wallet reads, account listing, transaction submission
and planners
```

`nft_ffi` builds `nft_core::Message` values and Borsh-encodes them. Each plan is an
actor-model transaction for `lez_core`'s `send_generic_public_transaction`: the
accounts it names, which one receives the message (the root), which sign, and the
program of each actor, always the NFT Program. It also decodes the NFT program's actor
state on an account.

The module reuses the host-loaded `lez_core` instance. It never opens a second wallet
and never creates account keys. Callers create fresh public accounts through the
wallet module, then pass their IDs to NFT operations.

## API

Every method returns a map. Success starts with `{ "status": "ok", "error": "" }`;
failure is `{ "status": "error", "error": "<stable_code>" }`.

Mutating success adds `transactionId`. The wallet simulates every send and refuses one
that would revert; that comes back as `transaction_refused` with a `reason`, the
wallet's error, which `lez_core` reports only as an error code. A transport failure,
or a wallet reply without a boolean `success` or, on success, without a transaction
hash, is `wallet_submission_failed`.

### Read and discovery

| Method | Arguments | Result payload |
| --- | --- | --- |
| `programInfo` | none | NFT Program ID in base58 and hex, `networkFingerprint` (the program ID hex), plus the binary's `imageIdHex` when one is configured |
| `inspectDefinition` | definition ID | `definition`: name, `printableSupplyRaw`, `metadata { standard, uri, creators }` |
| `inspectHolding` | holding ID | `holding`: `kind` `master` (`printBalanceRaw`) or `copy` (`owned`), its definition, `holdsNothing` |
| `walletNftAccounts` | none | every wallet account with NFT state that decodes |

Read results expose base58 IDs and matching lowercase `*Hex` fields; amounts are
decimal strings. An account without NFT state is `nft_program_mismatch`; undecodable
state is `invalid_account_data`.

### Operations

| Method | Arguments | Signs |
| --- | --- | --- |
| `createNft` | definition target, master target, name, printable supply raw, metadata standard, uri, creators, fee payer | definition, master |
| `initializeHolding` | definition, holding target, fee payer | the holding |
| `printNft` | master, recipient holding, fee payer | the master |
| `transfer` | sender holding, recipient holding, fee payer | the sender |
| `burn` | definition, holding, amount raw, fee payer | the holding |

- `createNft`: the name is 1 to 64 bytes (`invalid_name`), `uri` and `creators` at
  most 256 bytes each (`invalid_uri`, `invalid_creators`), the standard `Simple` or
  `Expanded` in any case (`invalid_metadata_standard`), the supply above 0
  (`bad_amount`).
- `transfer` moves the sender's whole value: a copy, or the master with all its print
  rights. There is no amount. A sender that holds nothing is `nothing_to_transfer`.
- `printNft` needs a master (`not_a_master`) with a print balance above 1
  (`print_supply_exhausted`).
- `burn` takes up to a master's print balance, or exactly 1 of an owned copy. The
  holding must be a master or copy (`invalid_holding_data`) of the given definition
  (`holding_definition_mismatch`) that holds something (`nothing_to_burn`).
- A transaction never names the same account twice (`duplicate_account_id`); the
  module checks this before reading any account.

Every operation takes the fee payer as its last argument: a funded public account in
the connected wallet. It may be one of the signers or a separate wallet account; a
non-signing participant is rejected with `invalid_fee_payer`.

## Account workflow

Creation and initialization targets must be public wallet accounts without NFT state:
`account_not_owned` otherwise, or `account_not_empty`. Other programs' state on the
same account (a token holding, say) doesn't matter. Create one first:

```bash
logosctl call lez_core create_account_public
```

A print or transfer recipient must already be a holding of the same NFT that holds
nothing, so initialize it first (`initializeHolding`). The module checks before
sending: `recipient_not_initialized`, `recipient_definition_mismatch` (a holding of
another NFT) or `recipient_not_empty`. Without that check, the chain refuses a
never-used recipient before the NFT Program even runs.

`lez_core` returns nothing for an account the sequencer doesn't know, and also when a
read fails, so the module can't tell the two apart. What that means depends on the
method:

- `inspectDefinition` and `inspectHolding` fail with `account_read_failed`.
- `walletNftAccounts` skips the account.
- Operation checks treat it as an account without state: a creation or
  initialization target counts as fresh, a recipient as `recipient_not_initialized`,
  a sender or burned holding as `invalid_holding_data`, a printing master as
  `not_a_master`.

A transport failure or a malformed account reply is `backend_error` everywhere.

## Build and test

From the repository root; the root flake supplies `nft_ffi`:

```bash
RISC0_DEV_MODE=1 cargo test -p nft_ffi
RISC0_DEV_MODE=1 cargo test -p integration_tests --test nft_ffi   # plans through the guest
nix build .#nft-module-tests -L                                    # C++ adapter and helper tests
nix build .#nft-module -L
```

New files must be tracked (or `git add -N`) for the flake to see them.

`tests/e2e/nft-module.sh` drives the module and `lez_core` through a headless
`logoscore` daemon against a real sequencer, one of the e2e suites (`e2e/README.md`).
It builds `logosctl` and both modules through nix; CI runs it as `E2E → logoscore → nft_module`:

```bash
LEZ_DIR=<logos-execution-zone checkout> make e2e SUITES=nft-module
```

## Runtime configuration

Set `NFT_PROGRAM_ID` (the deployed program's header account, base58 or hex) on the
process hosting the module. Optionally add `NFT_PROGRAM_BIN`: the module then requires
the bytecode deployed at `NFT_PROGRAM_ID` to be that binary, behind an immutable header
(`wallet program-loader deploy --immutable`), and reports its ImageID as `imageIdHex`. A
mutable header could be updated to other bytecode at the same address, so it doesn't
count. Without `NFT_PROGRAM_ID` (a binary alone included) the module is unconfigured
(`config_missing`). An invalid `NFT_PROGRAM_ID`, or a binary that is unreadable, doesn't
match or sits behind a mutable header, is `config_invalid`; a failed header read is
`backend_error`. `NFT_DEBUG=1` emits adapter diagnostics to the module's stderr.

A manual session with `logosctl` (from `github:logos-co/logos-logoscore-cli`, which
loads the dev `nft-module-install` / `lez_core#install` variants):

```bash
NFT_PROGRAM_ID=<header account> logosctl --config-dir <dir> -D -d
logosctl --config-dir <dir> module load lez_core      # dependency first
logosctl --config-dir <dir> module load nft_module
# true: the sequencer is external, reached over RPC
logosctl --config-dir <dir> call lez_core open <wallet_config.json> <storage.json> <password> true
logosctl --config-dir <dir> call nft_module programInfo
```

## Current limitations

- Public wallet accounts only; no private NFT flow.
- No NFT registry: `walletNftAccounts` sees only the connected wallet's accounts.
- On-chain state can change between the module's checks and inclusion; the NFT
  Program remains the final authority.
