# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Overview

This repo contains essential programs for the **Logos Execution Zone (LEZ)** — a zkVM-based execution environment built on [RISC Zero](https://risczero.com/). Programs run inside the RISC Zero zkVM (`riscv32im-risc0-zkvm-elf` target) and interact with the LEZ runtime via the `lee_core` library from `logos-execution-zone`.

Seven programs are implemented (the Makefile's `GUEST_PROGRAMS`, less the test-only `integration_tests` guest):
- **token** — Fungible token program (create definitions, initialize holdings, mint, burn, transfer, set the mint authority)
- **nft** — Non-fungible token program (create definitions, initialize holdings, transfer, print copies from a master, burn)
- **amm** — Automated market maker (constant product AMM with add/remove liquidity and swaps)
- **ata** — Associated Token Account program (derives and initializes deterministic token and NFT holdings for a given owner and definition)
- **stablecoin** — Collateral-backed position program (RAI-style CDPs: open positions, deposit/withdraw collateral, generate/repay debt, fee accrual, PI-controlled redemption price); spec in `docs/stablecoin/README.md`
- **twap_oracle** — TWAP oracle (provides canonical on-chain price accounts consumed by other programs)
- **token_mint_authority** — Testnet faucet (a rate-limited mint of a fixed amount per account and token, through a PDA mint authority)

`programs/common/revert` (`program-revert`) is the shared helper for expected reverts, and `programs/benchmark` holds cycle benchmarks outside the workspace.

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
RISC0_DEV_MODE=1 cargo test -p nft_program
RISC0_DEV_MODE=1 cargo test -p amm_program
RISC0_DEV_MODE=1 cargo test -p ata_program
RISC0_DEV_MODE=1 cargo test -p stablecoin_program
RISC0_DEV_MODE=1 cargo test -p twap_oracle_program
RISC0_DEV_MODE=1 cargo test -p token_mint_authority_program
RISC0_DEV_MODE=1 cargo test -p integration_tests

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
`scripts/build-guests.Dockerfile` to compile every guest crate
(`make build-programs PROGRAMS="token nft"` builds some) in one Docker
BuildKit build. Cargo git, registry, and target artifacts are shared through
BuildKit cache mounts; the workspace's own crates are rebuilt every time, so a
cache filled by another checkout can't change a binary. Each raw guest ELF is
packaged into the deployable RISC Zero `.bin` format, and only those final
program binaries are exported.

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

It generates the programs listed in the Makefile's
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

Generated IDL files live in `artifacts/`. CI runs `make idl PROGRAM=<program>` in each program's job and fails if `artifacts/` changes. The workspace `Cargo.toml` pins spel's `spel-attrs` and actor-model generator (`spel-framework-core`, used by `tools/idl-gen`) at its `v0.8.1` tag.

## Deployment

`wallet` ships with [LEZ](https://github.com/logos-blockchain/logos-execution-zone) and `spel` with the [SPEL](https://github.com/logos-co/spel.git) toolchain. `wallet` requires `LEE_WALLET_HOME_DIR` to point to a directory containing the wallet config.

**Note:** `spel` and `wallet` may use different versions of the wallet package. If `spel --idl <IDL> --program <PROGRAM_ID> --fee-payer <FEE_PAYER> send --root <ACTOR> [--signer <ACCOUNT>]... -- <message> ...` fails, ensure `seq_poll_timeout` is set in `$LEE_WALLET_HOME_DIR/wallet_config.json`.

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

# Deploy a program binary: creates a fresh header and its segment accounts, uploads the
# binary and prints the header account id (the program's address)
spel deploy target/guest/<program>.bin --fee-payer <funded-account>

# The same by hand, with accounts you created (see docs/testnet-runbook.md)
wallet program-loader deploy --elf target/guest/<program>.bin --header <header> \
  --segments <seg-1> ... <seg-N> --payer <funded-account>

# Print the ImageID of a built binary (not its address: that is the header account id)
spel program-id target/guest/<program>.bin
```

## Workspace Structure

```
Cargo.toml              # Workspace root (excludes guest crates and the benchmark)
programs/
  token/
    core/src/           # TokenState, Message/Internal, events (shared with guest)
    src/                # handle_message router; burn, initialize_holding, mint, new_definition,
                        # read_state, set_authority, transfer
    methods/            # Host-side zkVM method embedding (build.rs uses risc0_build::embed_methods)
    methods/guest/      # Guest binary (separate workspace, riscv32im target)
  nft/
    core/src/           # NftState, Message/Internal, events
    src/                # handle_message router; burn, initialize_holding, new_definition, print,
                        # read_state, transfer
    methods/, methods/guest/
  amm/
    core/src/           # AmmState, Message/Internal, events, PDA helpers (lib.rs)
    src/                # handle_message router; add, remove, swap, new_definition, config,
                        # reads (state replies), settlement, sync
    examples/           # amm_pdas: prints a namespace's config and a pool's PDAs
    methods/, methods/guest/
  ata/
    core/src/           # Message (message.rs), ATA seed derivation (lib.rs)
    src/                # handle_message (lib.rs) and its tests (tests.rs)
    examples/           # ata_pdas
    methods/, methods/guest/
  stablecoin/
    core/src/           # StablecoinState (Engine, Position), Message/Internal, PDAs, events, fixed-point math
    src/                # Router and one module per operation; the engine reads the clock and the oracle
    examples/           # stablecoin_pdas: prints the engine, definition, surplus holding and a vault
    methods/, methods/guest/
  twap_oracle/
    core/src/           # OracleState, Message/Internal, ReadPrice/PriceReply, addresses, events, price math
    src/                # Router and one module per operation; the current-tick actor reads the clock
    examples/           # twap_oracle_pdas
    methods/, methods/guest/
  token_mint_authority/
    core/src/           # FaucetState, Message/Internal, mint authority and allowance PDAs
    src/                # handle_message router; faucet_mint
    examples/           # mint_authority, faucet_allowance: print the faucet's PDAs
    methods/, methods/guest/
  common/revert/        # program-revert: explicit reverts (require!, revert!) with exit codes
  benchmark/            # Cycle benchmarks on the real guests (outside the workspace; make check-benchmark)
  integration_tests/
    src/                # Harness: real guests on a V03State, public and private (private.rs)
    tests/              # One file or directory per program (token, nft, amm, ata, stablecoin,
                        # twap_oracle, token_mint_authority), plus *_ffi (module FFIs against
                        # the guests), *_private, stablecoin_cycles and metered_reverts
    methods/guest/      # Test-only guests: a price source standing in for the AMM
tools/
  idl-gen/              # IDL generator (make idl)
  risc0-packager/       # Packages a raw guest ELF into the deployable .bin
modules/                # Logos core modules (amm, token, nft, stablecoin, oracle): C++ plugin + Rust FFI
e2e/                    # spel + wallet suites against a real sequencer; run.sh starts a local one
apps/
  amm/                  # QML UI for the AMM program (nix run .#amm-ui)
  token/                # QML UI for the token and NFT programs (nix run .#token-ui)
  shared/wallet/        # Logos.Wallet QML module shared by the apps
```

## Architecture

Every program is an actor program on LEZ's actor interface. Each follows a layered pattern:

1. **`*_core` crate** — the program's state type, its `Message` enum (anyone may send) and `Internal` enum (only its own actors may send), events, and PDA helpers. State and messages are Borsh-encoded; enums are append-only, since a variant's position is its Borsh tag. The IDL markers (`#[spel_attrs::message]`, `#[spel_attrs::state]`, `#[spel_attrs::event]`) sit here.

2. **Program crate** — `pub fn handle_message(input: &ReceiveInput) -> Response`. One call handles one message to one actor. The usual routing decodes `Internal` when `input.from_own_program()`, `Message` otherwise, and dispatches to one module per operation. The exceptions: the ATA is stateless and decodes every message as `Message`; programs that wait on another actor route its reply first — the AMM by its pending-read state, the stablecoin by sender (the clock, the configured oracle), the TWAP oracle and the faucet (`token_mint_authority`) on the clock's reply. Keep those reply paths ahead of the message decode when changing a handler. A `Response` keeps or sets the actor's state (`Response::keep_state`, `Response::set_state`) and may send messages to other actors. No I/O, so handlers are testable without the zkVM.

3. **`methods/guest`** — the guest binary, a single line: `lee_core::actor_entrypoint!(raw <crate>::handle_message);`. This is what gets compiled to RISC-V and ZK-proven.

4. **`methods`** — host crate that embeds the guest ELF for use in tests and deployment.

## Key Patterns

**Cross-program messages**: programs compose by sending messages from a `Response`: `.send_sync(actor, &message)` or `.send(SyncMessage::new(actor, message))` for a synchronous call, `.send_async(..)` for one that runs after them: to a public actor the transaction declares, LEZ delivers it in the same transaction, after the sender's synchronous messages. Authority passes on only explicitly, on the `SyncMessage`: `.with_pda_seeds(..)` for the sender's own PDAs, `.with_grants(..)` / `.with_lent_grant(..)` for grants. The AMM moves tokens by messaging the token program's holdings this way. Each program defines how its state is read, and only actors that support it answer: token, NFT and AMM actors reply to `ReadState` with a `StateReply`; a TWAP price actor replies to `ReadPrice` with a `PriceReply`.

**Program-Derived Addresses (PDAs)**: PDAs derive from the program's deployed id (its header account id, not its ImageID). The AMM's are in `amm_core`: `compute_config_pda`, `compute_pool_pda`, `compute_vault_pda`, `compute_liquidity_token_pda`, `compute_lp_lock_holding_pda` and `compute_protocol_fee_pda`. The `examples/*_pdas` binaries print a deployment's addresses.

**Expected failures revert**: use `program-revert`'s `require!`/`revert!`/`UnwrapOrRevert` with an exit code (`INVALID_INPUT`, …) for errors a caller can cause; plain panics are for broken invariants.

**Stablecoin conversations**: one engine actor on a PDA holds the parameters, the fee accumulator and the redemption price; a position is the stablecoin's state on its owner's own account (one per account). Owner and admin messages must be signed root messages (`is_authorized && from.is_none()`); admin messages go to the signer's own account (its seat), which forwards them to the engine. The engine parks the operation in `Engine::pending` while it waits for the clock's or the oracle's reply. `docs/stablecoin/README.md` is the spec.

**Verify guest builds before pushing**: `make clippy` runs with `RISC0_SKIP_BUILD=1` and never compiles the guests, so guest-only breakage passes locally and fails the program's CI job in its `Guest clippy` and `Build guest binary` steps. Run `make clippy-guest` as well — it is the only local check that compiles guest crates (those listed in the Makefile's `GUEST_PROGRAMS`).

**Testing**: Each program crate's unit tests call `handle_message` directly (no zkVM overhead); `programs/integration_tests` runs the real guests. Set `RISC0_DEV_MODE=1` to skip ZK proof generation when running integration tests that go through the zkVM. The Rust toolchain version is pinned in `rust-toolchain.toml`.
