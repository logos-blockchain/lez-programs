# AMM UI tests

UI-driven tests for the AMM app, driving the running app through the QML
inspector (framework from
[`logos-co/logos-qt-mcp`](https://github.com/logos-co/logos-qt-mcp)):

- `swap.mjs` selects two tokens, enters an amount, submits a swap, and verifies
  the **A/B** pool reserves changed **on-chain**.
- `create-pool.mjs` selects the **A/C** pair (which the setup script leaves
  unseeded — only A/B is created), submits a pool creation, and verifies the A/C
  pool now exists **on-chain**.
- `add-liquidity.mjs` selects the seeded **A/B** pair, asserts the CTA stays
  disabled until deposit amounts are entered, submits an add, and verifies the
  A/B pool reserves grew **on-chain**.
- `remove-liquidity.mjs` opens the wallet's seeded **A/B** position from the
  positions view, uses the Manage dropdown to open the remove sheet, withdraws
  **50%** (the slider default), submits, and verifies the A/B pool reserves shrank
  **on-chain**.
- `custom-token.mjs` pastes token **D**'s id (created on-chain by the setup but
  deliberately **absent** from the token config) into a Liquidity token slot and
  verifies the app resolves it, selects it, and **persists** it to the custom-token
  store — the "add an unlisted token by id" path. No pool / submit involved.
  Reads D's id from `testnet/custom-token-manifest.json`, written by the setup.
- `faucet-swap.mjs` funds a **brand-new** account ("Token A Holder 2") that starts
  with no token A: it submits a **FaucetMint** through the token-mint-authority
  program (via `spel`, out of band from the UI) from holder2 into its fresh token A
  holding. The holding signs the claim, so the token program initializes it. The test
  then **refreshes** the UI so the newly-funded holding appears in the sell picker,
  selects it, and swaps **A→B**, verifying the pool reserves changed **on-chain**. The
  UI's fee payer pays the swap's fee. Reads `testnet/faucet.json` (written by the
  setup) and needs `spel` on `PATH` plus `LEE_WALLET_HOME_DIR` pointing at the
  isolated test wallet.

## Isolation

Test runs never touch your personal setup. Everything test-related lives under
`apps/amm/tests/testnet/` and is git-ignored:

| Concern | Test (isolated) | Your local dev |
| --- | --- | --- |
| Wallet home | `apps/amm/tests/testnet/.wallet/` | `~/.lee/wallet/` |
| Token config | `apps/amm/tests/testnet/amm-tokens.json` | `apps/amm/amm-tokens.json` |

`testnet/setup-amm-testnet.sh` bootstraps an isolated wallet from a **fixed
mnemonic** (`test test … junk`) so the token/holding account ids are
deterministic and reproducible across machines, then deploys the programs,
creates a seeded pool, and writes the test token config.

## Full isolated run

From the **repo root**, with `wallet` / `spel` / `cargo` / `nix` on `PATH`, a
local sequencer running, and the guest binaries built (`make build-programs`). Start
from a fresh chain (`make clean-sequencer && make run-sequencer-standalone` in the LEZ
checkout): the setup deploys to fixed header labels. On a fresh chain, run the setup
with `FORCE_BOOTSTRAP=1` so it restores the test wallet again.

```bash
# 0. Once: build the JS test framework (symlinked where swap.mjs expects it)
nix build .#test-framework -o apps/amm/result-mcp

# 1. Bootstrap the isolated wallet + deploy programs + create the pool.
#    Writes apps/amm/tests/testnet/{.wallet, amm-tokens.json, amm-pools.json, ...}
#    and prints the launch command for step 2. Nothing else is touched.
FORCE_BOOTSTRAP=1 TEST_SEQUENCER_ADDR=http://127.0.0.1:3040 \
  apps/amm/tests/testnet/setup-amm-testnet.sh 2>&1 | tee /tmp/amm-setup.log

# The AMM program and config ids from the launch command the setup prints:
eval "$(grep -oE 'AMM_(PROGRAM|CONFIG)_ID=[1-9A-HJ-NP-Za-km-z]+' /tmp/amm-setup.log \
  | tail -2 | sed 's/^/export /')"

# 2. Terminal 1 — launch the UI against ONLY the isolated wallet + test tokens.
#    A new terminal doesn't have the ids: run the `eval` above in it first.
#    CUSTOM_TOKEN_CONFIG (where the app persists tokens added by id) defaults to the
#    per-user store; set it to an isolated path so custom-token.mjs controls the store
#    (it clears this file before + after running). Required for custom-token.mjs to
#    avoid touching your real custom-token store.
#    `nix run .#amm-ui` opens the app in Basecamp's standalone mode (Basecamp's dev
#    launcher hosting only this app and its backend module), not a separate shell.
LEE_WALLET_HOME_DIR=$(pwd)/apps/amm/tests/testnet/.wallet \
  AMM_PROGRAM_ID=$AMM_PROGRAM_ID \
  AMM_CONFIG_ID=$AMM_CONFIG_ID \
  TOKENS_CONFIG=$(pwd)/apps/amm/tests/testnet/amm-tokens.json \
  AMM_POOLS_CONFIG=$(pwd)/apps/amm/tests/testnet/amm-pools.json \
  CUSTOM_TOKEN_CONFIG=$(pwd)/apps/amm/tests/testnet/custom-tokens.json \
  nix run .#amm-ui

# 3. Terminal 2 — drive a test; watch it click through the live UI.
node apps/amm/tests/swap.mjs          # swap against the seeded A/B pool
node apps/amm/tests/create-pool.mjs   # create the (unseeded) A/C pool
node apps/amm/tests/add-liquidity.mjs # add liquidity to the seeded A/B pool
node apps/amm/tests/remove-liquidity.mjs # remove 50% from the seeded A/B pool
node apps/amm/tests/custom-token.mjs  # add token D (unlisted) by id

# faucet-swap needs spel on PATH + the isolated wallet home (so it can sign the mint)
LEE_WALLET_HOME_DIR=$(pwd)/apps/amm/tests/testnet/.wallet \
  node apps/amm/tests/faucet-swap.mjs # faucet-mint TKA to holder2, refresh, then swap
```

Headless variant (no window, launches the app in Basecamp itself, pass/fail only).
Run it from the repo root after step 1, with step 2's environment: Basecamp starts
the app with it. The tests read the setup's files from `apps/amm/tests/testnet/`
in the checkout (`AMM_TESTNET_DIR` names it when you run from elsewhere), and it
stops if `custom-token-manifest.json` or `faucet.json` there can't be opened.

```bash
LEE_WALLET_HOME_DIR=$(pwd)/apps/amm/tests/testnet/.wallet \
  AMM_PROGRAM_ID=$AMM_PROGRAM_ID \
  AMM_CONFIG_ID=$AMM_CONFIG_ID \
  TOKENS_CONFIG=$(pwd)/apps/amm/tests/testnet/amm-tokens.json \
  AMM_POOLS_CONFIG=$(pwd)/apps/amm/tests/testnet/amm-pools.json \
  CUSTOM_TOKEN_CONFIG=$(pwd)/apps/amm/tests/testnet/custom-tokens.json \
  nix run .#amm-ui-tests
```

## Notes

- **Wallet password.** The setup restores the test wallet with the storage password
  in `TEST_WALLET_PASSWORD`, empty by default, so its keys are stored in the clear
  and `wallet`/`spel` never prompt. **Connect** then opens it without asking; with
  a password set, enter it in the **Unlock wallet** dialog, and export the same
  `TEST_WALLET_PASSWORD` for `faucet-swap.mjs`.
- **Re-bootstrap.** `FORCE_BOOTSTRAP=1 apps/amm/tests/testnet/setup-amm-testnet.sh`
  re-restores the isolated `.wallet` (rewrites only that directory).
- **Overrides.** `TEST_WALLET_HOME`, `TEST_MNEMONIC`, `TEST_WALLET_PASSWORD`,
  `TEST_WALLET_DEPTH`, `TEST_SEQUENCER_ADDR` — see the script header.
- **Framework location.** `swap.mjs` loads `../result-mcp` by default; override
  with `LOGOS_QT_MCP=/abs/path/to/result-mcp`.
- **Artifacts.** On failure `swap.mjs` prints the `SwapCard` state and saves
  `apps/amm/tests/swap-*.png` (git-ignored) for inspection.

## Files

- `swap.mjs` — the end-to-end swap UI test (A/B pool).
- `create-pool.mjs` — the end-to-end create-pool UI test (creates the A/C pool).
- `add-liquidity.mjs` — the end-to-end add-liquidity UI test (adds to the A/B pool).
- `remove-liquidity.mjs` — the end-to-end remove-liquidity UI test (removes 50% from the A/B pool).
- `faucet-swap.mjs` — faucet-mint token A to a fresh account, refresh the UI, then swap A→B.
- `custom-token.mjs` — pastes the unlisted token D by id and checks the app resolves and
  persists it.
- `testnet/setup-amm-testnet.sh` — isolated testnet + wallet bootstrap: creates TKA..TKD,
  seeds the A/B pool only, deploys the faucet (every token's mint authority is the
  faucet PDA) and the NFT program, and deploys the stablecoin (writing `stablecoin.json`)
  unless `DEPLOY_STABLECOIN=0`. Writes `amm-tokens.json`, `amm-pools.json`,
  `amm-registry.json`, `custom-tokens.json`, `faucet.json` and
  `custom-token-manifest.json` under `testnet/`.
- `qml/`, `cpp/` — the module's own QML/C++ unit tests.
