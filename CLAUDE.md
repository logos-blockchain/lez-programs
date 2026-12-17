# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Overview

This repo contains essential programs for the **Logos Execution Zone (LEZ)** — a zkVM-based execution environment built on [RISC Zero](https://risczero.com/). Programs run inside the RISC Zero zkVM (`riscv32im-risc0-zkvm-elf` target) and interact with the LEZ runtime via the `lee_core` library from `logos-execution-zone`.

Five programs are implemented:
- **token** — Fungible and non-fungible token program (create, mint, burn, transfer, print NFTs)
- **amm** — Automated market maker (constant product AMM with add/remove liquidity and swaps)
- **ata** — Associated Token Account program (derives and initializes deterministic token accounts for a given owner and token definition)
- **stablecoin** — Collateral-backed position program (RAI-style CDPs: open positions, deposit/withdraw collateral, generate/repay debt, fee accrual, PI-controlled redemption price); spec in `docs/stablecoin/README.md`
- **twap_oracle** — TWAP oracle (provides canonical on-chain price accounts consumed by other programs)

## Build Commands

```bash
# Check all workspace crates (skips expensive guest ZK builds)
make clippy

# Lint the guest crates (compiles for the riscv32im target — slow, but CI runs it)
make clippy-guest

# Run all tests (dev mode skips ZK proof generation)
make test

# Run the app (wallet, AMM, token) C++ and QML tests
make test-apps

# Run tests for a single package
RISC0_DEV_MODE=1 cargo test -p token_program
RISC0_DEV_MODE=1 cargo test -p amm_program
RISC0_DEV_MODE=1 cargo test -p ata_program
RISC0_DEV_MODE=1 cargo test -p stablecoin_program
RISC0_DEV_MODE=1 cargo test -p twap_oracle_program

# Build and run the Logos module test suites (amm, token, nft, stablecoin, oracle)
make test-modules

# Run the e2e suites (e2e/, and the module suites in modules/<module>/tests/e2e/) against a
# fresh local sequencer; needs make build-programs, spel, nix for the module suites, and a LEZ
# checkout with sequencer_service (standalone) and wallet built. See e2e/README.md
LEZ_DIR=<logos-execution-zone checkout> make e2e [SUITES="token nft"]

# Format
make fmt

# Build all guest ZK binaries
make build-programs

# Build one guest directly only when debugging a single guest build
cargo risczero build --manifest-path programs/<program>/methods/guest/Cargo.toml
```

`make build-programs` uses `scripts/build-guests.sh` and
`scripts/build-guests.Dockerfile` to compile every guest crate ported to the actor
model (`make build-programs PROGRAMS="token nft"` builds some) in one Docker
BuildKit build. Cargo git, registry, and target artifacts are shared through
BuildKit cache mounts. Each raw guest ELF is packaged into the deployable RISC
Zero `.bin` format, and only those final program binaries are exported.

Built binaries output to:
`target/guest/<program>.bin`

Use `RISC0_DOCKER_CONTAINER_TAG` to override the guest builder image tag. Use
`RISC0_BUILD_CACHE_ID` to isolate BuildKit caches for clean benchmarks or
parallel experiments. Use `RISC0_DOCKER_BUILD_NETWORK` to opt in to a custom
Docker build network mode, such as `host`, when the default Docker build
network is not sufficient.

## CI

Each program, module and app is its own CI job. `scripts/ci-plan.py` picks the jobs a PR touches (all of them on pushes to `main` or when a global file such as `Cargo.lock` changes). When adding a program or module, register it in `COMPONENTS` in that script along with every in-repo crate it builds against; the plan job fails for unregistered ones. Each e2e suite (`e2e/suites/<suite>.sh`, or a module suite `modules/<module>/tests/e2e/<suite>.sh`) is its own job too, registered as `e2e("<suite>")`; its `# Programs:` line decides which program changes rerun it.

To land a cross-cutting change one layer at a time (e.g. a LEZ bump: programs first, then module FFIs, then apps), list the components that aren't ported yet in `.github/known-broken.txt`. CI skips them and adds a warning. Remove each entry in the PR that fixes that component. Dry-run locally with `scripts/ci-plan.py --files <path>...`.

## IDL Generation

Using the `idl-gen` crate (no external toolchain required — this is what CI uses):

```bash
make idl
```

It generates the programs ported to the actor model, listed in the Makefile's
`IDL_PROGRAMS`, from their core crates; `make idl PROGRAM=<program>` generates one.
Each core crate marks its message enum, state type and event trait with
`#[spel_attrs::message]`, `#[spel_attrs::state]` and `#[spel_attrs::event]`, so the
generator needs no flags. The markers sit behind the crate's `idl` feature
(`#[cfg_attr(feature = "idl", ...)]`), so guests don't build `spel-attrs`; the
generator reads them from source either way. Or individually:

```bash
cargo run -p idl-gen -- programs/<program>/core > artifacts/<program>-idl.json
```

Alternatively, using the `spel` CLI (same output):

```bash
spel generate-idl programs/<program>/core > artifacts/<program>-idl.json
```

Generated IDL files live in `artifacts/`. CI runs `make idl PROGRAM=<program>` in each program's job and fails if `artifacts/` changes. Unported programs keep their v1 IDLs until their ports. The workspace `Cargo.toml` pins spel's `spel-attrs` and actor-model generator (`spel-framework-core`, used by `tools/idl-gen`) at its `v0.8.1` tag.

## Deployment

`wallet` and `spel` are CLI tools that ship with the [SPEL](https://github.com/logos-co/spel.git) toolchain. `wallet` requires `LEE_WALLET_HOME_DIR` to point to a directory containing the wallet config.

**Note:** `spel` and `wallet` may use different versions of the wallet package. If `spel --idl <IDL> --program <PROGRAM_ID> --fee-payer <FEE_PAYER> -- <INSTRUCTION> ...` fails, ensure `seq_poll_timeout` is set in `$LEE_WALLET_HOME_DIR/wallet_config.json`.

Since LEZ v0.2.5, `--program` is the program's header account id (spel rejects a binary path), and every transaction is charged: pass `--fee-payer` with a funded wallet account, or the first signer pays. Since LEZ v0.4.0-rc3 the wallet simulates each send and refuses one that would revert (it would still pay its fee); `spel send` then prints `Refused in simulation, so not sent: <reason>` and exits `2`, the same code as an included no-op. Check the exit code, and verify state with `spel inspect`. `docs/testnet-runbook.md` has complete examples.

For testnet and mainnet deployments, build guest binaries with the release profile in each guest manifest:

```toml
[profile.release]
debug = 0
strip = "symbols"
```

That profile is part of the binary's ImageID. Since LEZ v0.2.5 the ImageID is not the program's address: a program is addressed by the header account it was deployed to, and every PDA derives from that id. Each deploy goes to a fresh header, so after every deploy update every value that depends on the program id before submitting transactions: client/config files, PDA-derived account addresses, AMM `token_program_id` and `twap_oracle_program_id`, and ATA `token_program_id` inputs. Do not mix ids from an old deployment with a new one.

```bash
# Build all guest binaries with the shared BuildKit cache
make build-programs

# Deploy a program binary to the sequencer (LEZ v0.2.5: header + segment accounts;
# see README.md "Deployment")
wallet program-loader deploy --elf target/guest/<program>.bin --header <header> \
  --segments <seg-1> ... <seg-N> --payer <funded-account>

# Print the ImageID of a built binary (not its address: that is the header account id)
spel -- program-id target/guest/<program>.bin
```

## Workspace Structure

```
Cargo.toml              # Workspace root (excludes guest crates)
programs/
  token/
    core/src/lib.rs     # Data types & Instruction enum (shared with guest)
    src/                # Program logic: burn, mint, transfer, initialize, new_definition, print_nft
    methods/            # Host-side zkVM method embedding (build.rs uses risc0_build::embed_methods)
    methods/guest/      # Guest binary (separate workspace, riscv32im target)
  amm/
    core/src/lib.rs     # Data types, Instruction enum, PDA computation helpers
    src/                # Program logic: add, remove, swap, new_definition
    methods/            # Host-side zkVM method embedding
    methods/guest/      # Guest binary (separate workspace)
  ata/
    core/src/lib.rs     # Data types & Instruction enum
    src/                # Program logic: create, burn, transfer
    methods/            # Host-side zkVM method embedding
    methods/guest/      # Guest binary (separate workspace)
  stablecoin/           # Ported to the actor model
    core/src/           # StablecoinState (Engine, Position), Message/Internal, PDAs, events, fixed-point math
    src/                # Router and one module per operation; the engine reads the clock and the oracle
    examples/           # stablecoin_pdas: prints the engine, definition, surplus holding and a vault
    methods/            # Host-side zkVM method embedding
    methods/guest/      # Guest binary on actor_entrypoint!(raw ..) (separate workspace)
  twap_oracle/          # Ported to the actor model
    core/src/           # OracleState, Message/Internal, ReadPrice/PriceReply, addresses, events, price math
    src/                # Router and one module per operation; the current-tick actor reads the clock
    methods/            # Host-side zkVM method embedding
    methods/guest/      # Guest binary on actor_entrypoint!(raw ..) (separate workspace)
  integration_tests/
    tests/              # Through the real guests on a V03State (token, nft, twap_oracle, stablecoin)
    methods/guest/      # Test-only guests: a price source standing in for the AMM
e2e/                    # spel + wallet suites against a real sequencer; run.sh starts a local one
apps/
  amm/                  # QML-based UI for the AMM program (Nix flake)
```

## Architecture

Each program follows a layered pattern:

1. **`*_core` crate** — shared types (Instructions, account data structs) serialized with Borsh for on-chain storage, serde for instruction passing. Also contains PDA seed computation (amm_core).

2. **Program crate** — pure functions that take `AccountWithMetadata` inputs and return `Vec<AccountPostState>` (and `Vec<ChainedCall>` for AMM). No I/O or state — all state transitions are deterministic and testable without the zkVM.

3. **`methods/guest`** — the guest binary wired to the LEZ framework via `spel-framework` using the `#[lez_program]` and `#[instruction]` proc macros. This is what gets compiled to RISC-V and ZK-proven.

4. **`methods`** — host crate that embeds the guest ELF for use in tests and deployment.

## Key Patterns

**Account data serialization**: On-chain account data uses Borsh (`BorshSerialize`/`BorshDeserialize`). Instructions use serde JSON. Both implement `TryFrom<&Data>` and `From<&T> for Data` for conversion.

**Program-Derived Addresses (PDAs)**: The AMM uses SHA-256-based PDAs (`compute_pool_pda`, `compute_vault_pda`, `compute_liquidity_token_pda` in `amm_core`) to derive deterministic account addresses for pools, vaults, and liquidity tokens.

**Chained calls**: The AMM's swap and liquidity operations compose with the token program via `ChainedCall` — the AMM instructs the token program to execute transfers as part of the same atomic operation.

**Stablecoin conversations**: the stablecoin is ported to the actor model. One engine actor on a PDA holds the parameters, the fee accumulator and the redemption price; a position is the stablecoin's state on its owner's own account (one per account). Owner and admin messages must be signed root messages (`is_authorized && from.is_none()`); admin messages go to the signer's own account (its seat), which forwards them to the engine. The engine parks the operation in `Engine::pending` while it waits for the clock's or the oracle's reply. `docs/stablecoin/README.md` is the spec.

**`Instruction` variants and guest entries must land together**: `#[lez_program]` generates an exhaustive `match` over the program's `Instruction` enum, so every variant needs a matching `#[instruction]` guest function. Adding a variant to a `*_core` crate without its guest entry fails the guest build with `error[E0004]: non-exhaustive patterns`. Split work so the variant, host function, and guest entry ship in the same PR.

**Verify guest builds before pushing**: `make clippy` runs with `RISC0_SKIP_BUILD=1` and never compiles the guests, so guest-only breakage (see above) passes locally and fails CI in both `Build Guest Programs` and `Lint`. Run `make clippy-guest` as well — it is the only local check that compiles guest crates (the ported ones, listed in the Makefile's `GUEST_PROGRAMS`).

**Testing**: Tests call program functions directly (no zkVM overhead). Set `RISC0_DEV_MODE=1` to skip ZK proof generation when running integration tests that go through the zkVM. The Rust toolchain version is pinned in `rust-toolchain.toml`.
