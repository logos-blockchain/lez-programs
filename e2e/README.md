# End-to-end suites

Shell suites that drive the deployed programs through `spel` and the LEZ `wallet` only, the way
a user does, against a real sequencer. Every step is checked on chain with `spel inspect`.
The integration tests (`programs/integration_tests`) cover the same programs in process, on a
`V03State`; these cover what they can't: the CLI, the wallet, private calls and the sequencer.

```
e2e/
  run.sh             # starts a local sequencer, deploys the programs, runs the suites
  build-tools.sh     # builds the sequencer and wallet from LEZ, spel from spel
  lib/chain.sh       # the local chain: standalone sequencer, wallet, funded fee payer
  lib/common.sh      # what every suite shares: steps, checks, the tally
  lib/logoscore.sh   # what the module suites share: logosctl, the module installs, the daemon
  suites/<suite>.sh  # one flow each; runnable on their own against any sequencer
modules/<module>/tests/e2e/<suite>.sh   # module suites, run the same way
```

Each suite is named after the program it tests, with `-private` for its private calls. A module
suite, `<program>-module`, drives a Logos core module and `lez_core` through a headless
`logoscore` daemon instead of `spel`, and lives with its module.

| Suite | Covers |
|---|---|
| `token` | create, initialize, transfer, mint, burn; refusals; CLI guardrails |
| `token-private` | private holdings, recovery-bound and sealed credits, a credit waiting for its holding, a recipient in a second wallet |
| `nft` | create, print, transfer, burn; refusals; one account under two programs; IDL guardrails |
| `nft-private` | private holdings, prints and sealed transfers, a copy waiting for its holder, a recipient in a second wallet |
| `token_mint_authority` | faucet claims into existing and fresh holdings, cooldown, refusals |
| `token_mint_authority-private` | faucet claims by private claimants |
| `token-module` | `token_module`: create, initialize, transfer, burn, mint, the mint authority (also minting into its own holding), revocation; refusals before sending and in simulation |
| `nft-module` | `nft_module`: create, initialize, print, transfer, burn; refusals before sending and in simulation |
| `oracle-module` | `oracle_module`: a key creates its feed, opens a window and moves its price; anyone records and publishes, the source paying for its own record; refusals before sending |

## Versions

The suites run against the LEZ and spel versions this repo builds against, which the workspace
`Cargo.toml` pins: LEZ at the `lee_core` tag, spel at the `spel-attrs` tag. CI reads both from
there.

## Running locally

Needs Docker (for the guests), `jq`, `openssl` and `cargo` (and nix, for the module suites), and checkouts of
[logos-execution-zone](https://github.com/logos-blockchain/logos-execution-zone) and
[spel](https://github.com/logos-co/spel) at the tags `Cargo.toml` pins, built:

```bash
e2e/build-tools.sh lez <LEZ checkout>     # its sequencer and wallet
e2e/build-tools.sh spel <spel checkout>   # then put <spel checkout>/target/release on PATH

make build-programs PROGRAMS="token nft token_mint_authority twap_oracle"
LEZ_DIR=<LEZ checkout> make e2e                      # every suite
LEZ_DIR=<LEZ checkout> make e2e SUITES="token nft"   # some
```

`run.sh` starts the sequencer on `127.0.0.1:3040` (stop any other one first) in RISC Zero dev
mode, so private calls run their guests but fake their receipts. It checks the tools every
selected suite lists in its `e2e_init` line before starting, and deploys each program once,
immutable, for every suite to reuse. Everything it writes, logs
included, goes to `WORK_DIR`: by default a new `${TMPDIR:-/tmp}/lez-programs-e2e.XXXXXX` each
run, which it prints. A `WORK_DIR` you set is emptied first, if it is empty or an earlier run's
and that run has ended; it refuses any other.

A suite also runs on its own against a sequencer you started, testnet included (the private
suites need a dev-mode sequencer); each header says how. `<PROGRAM>_PROGRAM` (`TOKEN_PROGRAM`,
`NFT_PROGRAM`, `TOKEN_MINT_AUTHORITY_PROGRAM`) reuses a deployed program instead of deploying
`target/guest/<program>.bin`; `<PROGRAM>_PROGRAM_BIN` names the binary deployed there, for a
module suite that checks it (`run.sh` sets both). A suite that deploys a program itself deploys
it immutable too.

## CI

Each suite is its own job, `E2E → spel-cli → <program>`, `E2E → spel-cli → <program> (private)`
or `E2E → logoscore → <module>`, which runs `run.sh <suite>` against its own sequencer and
uploads `WORK_DIR/logs` when it fails. `scripts/ci-plan.py` picks the suites a PR touches: a
change to the suite, to `e2e/lib/` or `run.sh`, to a program the suite deploys, to a module
suite's module, or to a global file. Three jobs build what the suites share once, in parallel:
`E2E → build → sequencer and wallet` and `E2E → build → spel` run `build-tools.sh` at the
pinned tags, and cache the binaries by tag and by `build-tools.sh`'s hash to skip the next
build; `E2E → build → guests` builds the guests every selected suite deploys. All three hand
what they built to the suite jobs as artifacts of the run, which, unlike cache entries, GitHub
doesn't evict while the run needs them. A suite listed in `.github/known-broken.txt` as
`e2e:<suite>` is skipped.

## Adding a suite

Add `suites/<suite>.sh`: name the programs it deploys in a `# Programs: <program>...` header
line, source `lib/common.sh`, call `e2e_init` (with `--private` for private calls, and the
tools it needs, `cargo` and `nix` included: CI sets up Rust and Nix only for suites that list
them), get each program with `program_address <program>`, use `send`/`send_private`/`refused`/`expect`, with
`because` after each refusal, and end with `e2e_finish`. Register it as `e2e("<suite>")` in
`COMPONENTS` in `scripts/ci-plan.py` (the plan fails until you do). From the `# Programs:` line,
`run.sh` knows what to deploy and CI knows which guests to build and which program changes rerun
the suite.

A module suite is `modules/<module>/tests/e2e/<program>-module.sh`: it sources `lib/logoscore.sh`
after `lib/common.sh`, calls `e2e_init nix` and `logoscore_init <module>`, creates its accounts
with `new_account`, starts the daemon with `logoscore_start <PROGRAM>_PROGRAM_ID=...`, and checks
with `module_send`, `module_refused` and `eventually`. CI also reruns it on a change to its
module. Register it the same way.
