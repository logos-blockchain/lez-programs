# lez-programs

Essential programs for the **Logos Execution Zone (LEZ)** — a zkVM-based execution environment built on [RISC Zero](https://risczero.com/). Programs run inside the RISC Zero zkVM (`riscv32im-risc0-zkvm-elf` target) and interact with the LEZ runtime via the `lee_core` library.

## Programs

| Program | Description |
|---|---|
| **token** | Fungible token program — create definitions, initialize holdings, mint/burn tokens, transfer, set the mint authority |
| **nft** | Non-fungible token program — create definitions, initialize holdings, transfer, print copies from a master, burn |
| **amm** | Constant-product AMM — add/remove liquidity and swap by messaging the token program |
| **ata** | Associated Token Account program — derives and initializes deterministic token and NFT holding accounts for a given owner and definition |
| **stablecoin** | Collateral-backed debt positions (RAI-style) — deposit/withdraw collateral, generate/repay debt, stability fee accrual and a PI-controlled redemption price ([spec](docs/stablecoin/README.md)) |
| **twap_oracle** | TWAP oracle — provides canonical on-chain price accounts consumed by other programs (e.g. stablecoin) |
| **token-mint-authority** | Testnet faucet. An authorized recipient can claim 10,000 tokens every 24 hours per definition. Each token deployment has its own faucet mint-authority PDA. |

## Apps

| App | Description |
|---|---|
| **amm** | QML-based UI for interacting with the AMM program (`nix run .#amm-ui`) |
| **token** | QML-based UI for creating and inspecting token and NFT assets (`nix run .#token-ui`) |

Both use the shared wallet QML module in `apps/shared/wallet`.

## Running Apps

Apps live under `apps/` and are standalone UI applications. Each app has its own `README.md` with full details.

Apps use [Nix](https://nixos.org/) flakes. Enable flakes if you haven't already:

```bash
mkdir -p ~/.config/nix && echo "experimental-features = nix-command flakes" >> ~/.config/nix/nix.conf
```

### Example (`apps/amm`)

The AMM UI is built from the **repository-root** flake (which also provides the
`amm_client_ffi` library it links). Run it from the repo root by its named
attribute — there is no bare `nix run .` default, so future apps are
`nix run .#<name>`:

```bash
# Run the app (from the repo root)
nix run .#amm-ui

# Update pinned dependencies
nix flake update
```

To use the Swap view, also set `AMM_PROGRAM_ID` (the deployed AMM program's
address), `AMM_CONFIG_ID` (its config account) and `TOKENS_CONFIG` (your token
list) — use absolute paths, from the repo root:

```bash
AMM_PROGRAM_ID=<deployed-amm-program-id> \
AMM_CONFIG_ID=<amm-config-id> \
TOKENS_CONFIG=$(pwd)/apps/amm/amm-tokens.json \
nix run .#amm-ui
```

See `apps/amm/README.md` for full details on these variables.

## Prerequisites

- **Rust** — install via [rustup](https://rustup.rs/). The pinned toolchain version is set in `rust-toolchain.toml`.
- **RISC Zero toolchain** — required to build guest ZK binaries:

  ```bash
  cargo install cargo-risczero
  cargo risczero install
  ```
- **SPEL CLI** for actor IDLs and messages. [Installation](#interacting-with-actor-programs-via-spel)
- **LEZ** — provides `wallet` CLI. Install from [logos-blockchain/logos-execution-zone](https://github.com/logos-blockchain/logos-execution-zone)

## Build & Test

```bash
# Lint the entire workspace (skips expensive guest ZK builds)
make clippy

# Format
make fmt

# Run unit tests for all programs (no zkVM, no ZK proof generation)
RISC0_DEV_MODE=1 cargo test -p token_program -p nft_program -p amm_program -p ata_program -p stablecoin_program -p twap_oracle_program -p token_mint_authority_program

# Run integration tests (dev mode skips ZK proof generation)
RISC0_DEV_MODE=1 cargo test -p integration_tests

# Run all tests
make test
```

Integration tests live in `programs/integration_tests/tests/` and run the real guests end-to-end through the zkVM, using `RISC0_DEV_MODE=1` to skip proof generation. Each program has its own test file (`token.rs`, `nft.rs`, `amm.rs`, `ata.rs`, `stablecoin.rs`, `twap_oracle.rs`, `token_mint_authority.rs`, some with a same-named directory of submodules). Alongside them:

- `token_ffi.rs`, `nft_ffi.rs` — the modules' FFI transaction plans against the real guests
- `token_private.rs`, `nft_private.rs` — privacy-preserving transactions
- `stablecoin_cycles.rs` — zkVM cycles charged per stablecoin transaction
- `metered_reverts.rs` — metered settlement of expected reverts

## Compile guest binaries

From the repository root, build the release binaries with Docker BuildKit.
Set `PROGRAMS` to the space-separated names of the programs to build.

```bash
make build-programs PROGRAMS=token
```

The build writes each deployable binary to `target/guest/<program>.bin`.

## Deployment

Set `PAYER` to a funded account in your configured LEZ wallet. SPEL creates
the header and segment accounts, uploads the binary, and prints the deployed
header address on stdout. Use that address in subsequent calls.

```bash
TOKEN=$(spel deploy target/guest/token.bin --fee-payer "$PAYER")
```

From a program directory with a `spel.toml`, `spel deploy --fee-payer "$PAYER"`
uses its configured binary. Every deployment gets a fresh address. To inspect
the code's ImageID locally, run `spel program-id target/guest/token.bin` from
the repository root.

## Interacting with actor programs via SPEL

The LEZ v0.4 actor programs use SPEL IDL v2. Install the CLI from the same
revision as the workspace's IDL generator, using SPEL's Rust toolchain.

```bash
cargo +1.98.1 install --locked --git https://github.com/logos-co/spel.git \
  --tag v0.8.1 spel
```

Run `make idl` from the repository root to regenerate every program's IDL under
`artifacts/` (`make idl PROGRAM=<program>` for one); CI runs the same and fails if
`artifacts/` changes. To print one IDL, give SPEL its core crate. From
a program directory with a `spel.toml`, `spel generate-idl` finds the core crate
and `spel encode` loads the program's IDL. Both commands work offline.

```bash
spel generate-idl programs/token/core
```

To transfer one base unit between two existing public token holdings, set
`TOKEN` to the deployed token program's header address, `FROM` and `TO` to the
holding addresses, and `PAYER` to a funded wallet account. The source holding
receives and signs the message. SPEL declares the destination token actor from
the `to` field.

```bash
spel --idl artifacts/token-idl.json --program "$TOKEN" --fee-payer "$PAYER" \
  send --root "$FROM" --signer "$FROM" -- transfer --to "$TO" --amount 1
spel --idl artifacts/token-idl.json --program "$TOKEN" inspect "$TO"
```

For public sends, exit status 0 means a declared actor changed. Status 2 means
simulation refused the call or the included transaction changed no declared
actor. Status 1 reports an error. The token and NFT guides cover actor calls; the
testnet runbook deploys every program and runs the AMM, its TWAP oracle, the faucet and
the stablecoin end to end.
[Token guide](docs/token/README.md) · [NFT guide](docs/nft/README.md) · [Testnet runbook](docs/testnet-runbook.md)

### Claim from the v0.4 faucet

Derive the mint authority and allowance from the **deployed faucet and token program IDs**.
Use the first address as the token definition’s `mint_authority`. The second is specific
to the claimant and definition. Both commands take base58 account IDs.

```bash
cargo run -q -p token_mint_authority_program --example mint_authority -- \
  "$FAUCET" "$TOKEN"
cargo run -q -p token_mint_authority_program --example faucet_allowance -- \
  "$FAUCET" "$TOKEN" "$CLAIMANT" "$DEFINITION"
```

With a v2 IDL-compatible `spel`, send a public claim to the claimant’s faucet actor.
Set `AUTHORITY` and `ALLOWANCE` to the addresses above. The clock actor below is
`clock_core::clock_actor()` in LEZ v0.4.1. Its program id changes between LEZ
versions: `spel inspect 4BdcjoXkq786TMWcBGGHqcxeLYMZmn17rL4eM9ZyRWNT` lists it. This
example credits an existing holding. Add `--signer "$HOLDING"` when opening a fresh
holding in the same claim.

```bash
CLOCK_ACTOR=4BdcjoXkq786TMWcBGGHqcxeLYMZmn17rL4eM9ZyRWNT@7timEoFDdtDAjQdKWNB5GFAHBAtZy6j1hfu6UKvjoki2
spel --idl artifacts/token_mint_authority-idl.json --program "$FAUCET" --fee-payer "$PAYER" \
  send --root "$CLAIMANT" --signer "$CLAIMANT" --no-auto-actors \
  --actor "$ALLOWANCE" --actor "$CLOCK_ACTOR" --actor "$HOLDING" \
  --actor "$HOLDING@$TOKEN" --actor "$AUTHORITY@$TOKEN" --actor "$DEFINITION@$TOKEN" \
  -- faucet-mint --token-program-id "$TOKEN" --definition "$DEFINITION" --to "$HOLDING"
```

A successful claim credits 10,000 tokens (18 decimals) and starts the 24-hour cooldown.
A rejected claim changes neither the allowance nor the balance.

### Poke the stablecoin

The stablecoin's messages are actor calls too. The fee poke is permissionless: its root is
the engine, and it reaches the clock and, when fees accrued, the stablecoin definition and
the surplus holding under the token program.

```bash
spel --idl artifacts/stablecoin-idl.json --program "$STABLECOIN" --fee-payer "$PAYER" \
  send --root "$ENGINE" --actor "$CLOCK_ACTOR" \
  --actor "$STABLECOIN_DEFINITION@$TOKEN" --actor "$SURPLUS_HOLDING@$TOKEN" \
  -- accrue-stability-fee
```

`cargo run -p stablecoin_program --example stablecoin_pdas -- "$STABLECOIN"` prints the
engine, stablecoin definition and surplus holding ids.
[`docs/stablecoin/README.md`](docs/stablecoin/README.md) §9.5 lists the root, the declared
actors and the signers of every stablecoin message.
