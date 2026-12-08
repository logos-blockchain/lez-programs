# End-to-end suites

Shell suites that drive the deployed programs through `spel` and the LEZ `wallet` only, the way
a user does, against a real sequencer. Every step is checked on chain with `spel inspect`.
The integration tests (`programs/integration_tests`) cover the same programs in process, on a
`V03State`; these cover what they can't: the CLI, the wallet, private calls and the sequencer.

```
e2e/
  run.sh             # starts a local sequencer, deploys the programs, runs the suites
  lib/chain.sh       # the local chain: standalone sequencer, wallet, funded fee payer
  lib/common.sh      # what every suite shares: steps, checks, the tally
  suites/<suite>.sh  # one flow each; runnable on their own against any sequencer
```

Each suite is named after the program it tests, with `-private` for its private calls.

| Suite | Covers |
|---|---|
| `token` | create, initialize, transfer, mint, burn; refusals; CLI guardrails |
| `token-private` | private holdings, recovery-bound and sealed credits, a credit waiting for its holding, a recipient in a second wallet |
| `nft` | create, print, transfer, burn; refusals; one account under two programs; IDL guardrails |
| `nft-private` | private holdings, prints and sealed transfers, a copy waiting for its holder, a recipient in a second wallet |
| `token_mint_authority` | faucet claims into existing and fresh holdings, cooldown, refusals |
| `token_mint_authority-private` | faucet claims by private claimants |

## Running locally

Needs Docker (for the guests), `spel` v0.8.1 or later, `jq`, `openssl` and `cargo`, and a
[logos-execution-zone](https://github.com/logos-blockchain/logos-execution-zone) checkout at the
tag `Cargo.toml` pins (`lee_core`), with its sequencer and wallet built:

```bash
# in the LEZ checkout
cargo build --release --features standalone -p sequencer_service
cargo build --release -p wallet

# here
make build-programs PROGRAMS="token nft token_mint_authority"
LEZ_DIR=<LEZ checkout> make e2e                      # every suite
LEZ_DIR=<LEZ checkout> make e2e SUITES="token nft"   # some
```

`run.sh` starts the sequencer on `127.0.0.1:3040` (stop any other one first) in RISC Zero dev
mode, so private calls run their guests but fake their receipts. Everything it writes, logs
included, goes to `WORK_DIR` (default `${TMPDIR:-/tmp}/lez-programs-e2e`), which it recreates.

A suite also runs on its own against a sequencer you started, testnet included (the private
suites need a dev-mode sequencer); each header says how. `<PROGRAM>_PROGRAM` (`TOKEN_PROGRAM`,
`NFT_PROGRAM`, `TOKEN_MINT_AUTHORITY_PROGRAM`) reuses a deployed program instead of deploying
`target/guest/<program>.bin`.

## CI

Each suite is its own job, `E2E → <program>` or `E2E → <program> (private)`, which runs `run.sh <suite>` against its own
sequencer and uploads `WORK_DIR/logs` when it fails. `scripts/ci-plan.py` picks the suites a PR
touches: a change to the suite, to `e2e/lib/` or `run.sh`, to a program the suite deploys, or
to a global file. `E2E → sequencer, wallet and spel` builds what the suites share once and
caches it by tag: LEZ's sequencer and wallet at the `lee_core` tag in `Cargo.toml`, spel at the
`spel-attrs` tag. A suite listed in `.github/known-broken.txt` as `e2e:<suite>` is skipped.

## Adding a suite

Add `suites/<suite>.sh`: name the programs it deploys in a `# Programs: <program>...` header
line, source `lib/common.sh`, call `e2e_init` (with `--private` for private calls), get each
program with `program_address <program>`, use `send`/`send_private`/`expect`/`because`, and end
with `e2e_finish`. Register it as `e2e("<suite>")` in `COMPONENTS` in `scripts/ci-plan.py` (the
plan fails until you do). From the `# Programs:` line, `run.sh` knows what to deploy and CI knows
which guests to build and which program changes rerun the suite.
