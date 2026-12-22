#!/usr/bin/env bash
#
# setup-amm-testnet.sh
# --------------------
# Deploy the token/amm/twap/token-mint-authority/nft programs, mint four fungible
# tokens, initialize the AMM, and create the A/B pool — from scratch — against a
# LEZ v0.4.1 sequencer, then deploy and initialize the stablecoin
# (scripts/deploy-stablecoin.sh; DEPLOY_STABLECOIN=0 skips it). This is the
# prerequisite state the AMM UI tests exercise: swap.mjs swaps against the seeded
# A/B pool, create-pool.mjs creates the (deliberately unseeded) A/C pool, and
# custom-token.mjs adds token D by id. Run it once, then launch the UI / run the
# tests.
#
# FAUCET MINT AUTHORITY: every test token's `mint_authority` is set — at
# NewFungibleDefinition time — to the token-mint-authority (faucet) program's
# mint-authority PDA for the token program, derived from both programs' ids.
# The initial supply is still minted to the holding accounts at creation (that's
# independent of mint_authority), so the pool still seeds normally; but AFTER that
# the only way to mint more of these tokens is through the faucet. That's what
# lets a brand-new account fund itself before swapping — the follow-up faucet e2e
# test relies on this wiring.
#
# Token D is created ON-CHAIN but deliberately LEFT OUT of the written token config
# (amm-tokens.json) — it is the "custom" token the custom-token.mjs test pastes by
# id to confirm the liquidity view resolves and adds an unlisted token. Its id is
# written to custom-token-manifest.json for that test to read.
#
# DETERMINISTIC TEST WALLET: by default the script bootstraps an ISOLATED wallet
# (git-ignored, under this folder) by restoring it from a fixed BIP-39 mnemonic
# and creating its accounts in a fixed order. The wallet's BIP-32 key tree makes
# those account ids reproducible across machines, so the whole team gets the
# same token/holding ids — and the script auto-writes
# apps/amm/tests/testnet/amm-tokens.json from them for the UI. It never touches
# your personal ~/.lee/wallet.
#
# Program IDs and all AMM PDAs (config, pool, vaults, LP, tick) are DERIVED at
# runtime from the deployed binaries + the token definition accounts, so this
# script stays correct even if you rebuild the guest binaries: since LEZ v0.2.5 a
# program is addressed by the account id of its deployed `ProgramHeader`, which this
# script creates from a fixed label, so the address survives a rebuild. What a rebuild
# CAN change is the segment count (bigger binary => more 96 KiB chunks), and segments
# are write-once, so a re-deploy needs a fresh set of segment accounts.
#
# Prerequisites (managed by you, outside this script):
#   - `wallet` and `spel` on PATH (from the SPEL toolchain)
#   - a LEZ v0.4.1 sequencer (`make run-sequencer-standalone` in the LEZ
#     checkout; TEST_SEQUENCER_ADDR if it isn't at 127.0.0.1:3040) and a funded
#     account paying every fee. By default that is the account the local debug
#     genesis funds, imported into the test wallet (see DEPLOY_PAYER below).
#   - `cargo` (to run the amm_pdas and faucet PDA examples) and `jq`
#   - the guest .bin files already built (`make build-programs`, which writes
#     target/guest/<program>.bin; older per-guest docker builds are used as a
#     fallback)
#   - the IDL files under artifacts/ (`make idl`)
#
# Usage (from anywhere in the repo):
#   apps/amm/tests/testnet/setup-amm-testnet.sh
#   TEST_SEQUENCER_ADDR=http://127.0.0.1:8080 apps/amm/tests/testnet/setup-amm-testnet.sh
#   FORCE_BOOTSTRAP=1 ...        # re-restore the test wallet (rewrites its storage)
#   TEST_DEPLOY_PAYER=<id> ...   # pay fees from another funded account in the test wallet
#
set -euo pipefail

# Resolve the repo root robustly regardless of where the script lives / is called
# from. Prefer git; fall back to walking up from this script's directory.
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="${REPO_ROOT:-$(git -C "$SCRIPT_DIR" rev-parse --show-toplevel 2>/dev/null || (cd "$SCRIPT_DIR/../../../.." && pwd))}"
cd "$REPO_ROOT"
# shellcheck disable=SC1091
source "$REPO_ROOT/scripts/workspace-env.sh"

###############################################################################
# TEST WALLET — isolated + deterministic
###############################################################################

# Dedicated wallet home for tests. Kept out of git (see .gitignore). The wallet
# and spel read LEE_WALLET_HOME_DIR (the old NSSA_WALLET_HOME_DIR is unused).
TEST_WALLET_HOME="${TEST_WALLET_HOME:-$SCRIPT_DIR/.wallet}"
export LEE_WALLET_HOME_DIR="$TEST_WALLET_HOME"

# Silence the wallet's `Transaction data is {tx:?}` dump, which Debug-prints the whole
# transaction -- for a deploy that is the entire 96 KiB segment as a byte array, once per
# segment. The hash and the "included in block" line are printed outside this guard, so
# nothing needed for diagnosis is lost. Set SHOW_TX_DATA=1 to get the dump back.
[ "${SHOW_TX_DATA:-0}" = "1" ] || export SUPPRESS_VERBOSE_PRINTS=1

# The deterministic test seed. A wallet restored from this mnemonic yields the
# same account ids every time, which is why they can be shared/pinned.
TEST_MNEMONIC="${TEST_MNEMONIC:-test test test test test test test test test test test junk}"
# The wallet reads its password from LEE_WALLET_PASSWORD and never prompts when it is
# set. Empty keeps the storage unencrypted, so spel (and faucet-swap.mjs) can sign
# without a prompt.
TEST_WALLET_PASSWORD="${TEST_WALLET_PASSWORD:-}"
export LEE_WALLET_PASSWORD="$TEST_WALLET_PASSWORD"
TEST_WALLET_DEPTH="${TEST_WALLET_DEPTH:-3}"
# Optional: point the test wallet's config at your sequencer. Leave empty to use
# whatever the wallet home is already configured with.
TEST_SEQUENCER_ADDR="${TEST_SEQUENCER_ADDR:-}"

# Sequencer confirmation poll. The wallet poller (lee `lez/wallet/src/poller.rs`)
# calls get_transaction up to `seq_tx_poll_max_blocks` times, sleeping
# `seq_poll_timeout` BETWEEN polls — despite its name that field is the inter-poll
# DELAY, not a total timeout, so total wait ≈ blocks × delay. The wallet defaults
# (5 × 12s ≈ 48s) can abort a tx that confirms a little later. Widen the window by
# raising the NUMBER of polls and keeping the delay short so detection stays
# responsive (40 × 3s ≈ 2min). Do NOT inflate the delay — a large delay just polls
# rarely and appears to hang. Override via env.
TEST_SEQ_TX_POLL_MAX_BLOCKS="${TEST_SEQ_TX_POLL_MAX_BLOCKS:-40}"
TEST_SEQ_POLL_TIMEOUT="${TEST_SEQ_POLL_TIMEOUT:-3s}"

# Deterministic accounts, created in THIS fixed order after a fresh restore so
# their ids are reproducible. Resolved to ids at runtime via `wallet account id`.
# token-c-*/token-d-*/holder2-* are APPENDED (not inserted) so the pre-existing a/b/lp ids don't shift.
# Token C has no seeded pool — the create-pool UI test (apps/amm/tests/create-pool.mjs)
# creates the A/C pool itself, minting its own LP holding via the app.
# Token D is created but LEFT OUT of the token config — the custom-token UI test
# (apps/amm/tests/custom-token.mjs) adds it by id.
# holder2 / holder2-a-holding are the "Token A Holder 2" pair for the faucet-swap UI
# test (apps/amm/tests/faucet-swap.mjs): holder2 is the faucet recipient/signer and
# rate-limit subject; holder2-a-holding is its (initially empty) token A holding that
# the faucet mints into. They deliberately start with NO token A so the test can prove
# the account only appears in the swap picker after a faucet mint + UI refresh. The
# faucet requires recipient != user_holding, hence two accounts.
# `amm-owner` is a dedicated account that signs `initialize` — the AMM instance's
# namespace owner. All three are appended last so the existing accounts keep their ids.
ACCOUNT_LABELS=(token-a-def token-a-holding token-b-def token-b-holding lp-holding token-c-def token-c-holding token-d-def token-d-holding holder2 holder2-a-holding amm-owner)

# --- Deploy accounts (LEZ v0.2.5) ---
# `wallet deploy-program` is gone: a program is now a chain of write-once segment
# accounts plus a header account, and every one of them is an explicit argument
# (`wallet program-loader` never generates keys). So each program needs one header
# account and one account per 96 KiB chunk of its binary.
#
# DEPLOY_SEGMENT_SLOTS is a fixed reservation, not the actual count. The count comes
# from the binary at deploy time; reserving a fixed number of labels keeps every
# account id in this script deterministic even when a rebuild changes a binary's size.
# Only the first N slots of each program are passed to the deploy. The protocol cap is
# MAX_PROGRAM_SEGMENTS = 20; today's binaries need 3-6.
DEPLOY_PROGRAMS=(token amm twap mint-authority stablecoin)
DEPLOY_SEGMENT_SLOTS=10

for _prog in "${DEPLOY_PROGRAMS[@]}"; do
  ACCOUNT_LABELS+=("${_prog}-header")
  for _i in $(seq 1 "$DEPLOY_SEGMENT_SLOTS"); do
    ACCOUNT_LABELS+=("${_prog}-seg-${_i}")
  done
done
unset _prog _i

# The stablecoin's accounts come last, so every label above keeps its id:
# collateral-def/-holding back a dedicated faucet-mintable collateral token,
# stablecoin-admin is the selected initial administrator; stablecoin-header signs
# Initialize. stablecoin-oracle-source is the oracle's key price source: its
# current-tick actor lives on its account, and it signs the oracle's creation.
ACCOUNT_LABELS+=(collateral-def collateral-holding stablecoin-admin stablecoin-oracle-source)

# The NFT program's accounts come after those, for the same reason. The token app's
# Basecamp e2e reads its address from the nft-header label.
ACCOUNT_LABELS+=(nft-header)
for _i in $(seq 1 "$DEPLOY_SEGMENT_SLOTS"); do
  ACCOUNT_LABELS+=("nft-seg-${_i}")
done
unset _i

###############################################################################
# CONFIG — non-account parameters (edit freely)
###############################################################################

# --- Program binaries (docker release builds; image ids must match deployment) ---
# `make build-programs` writes target/guest/<program>.bin; older per-guest
# `cargo risczero build` output lives under methods/guest/target/.../docker/.
# Prefer the former, fall back to the latter. Each is overridable via env.
guest_bin() {
  local program="$1"
  local shared="target/guest/$program.bin"
  local legacy="programs/$program/methods/guest/target/riscv32im-risc0-zkvm-elf/docker/$program.bin"
  if [ -f "$shared" ] || [ ! -f "$legacy" ]; then printf '%s' "$shared"; else printf '%s' "$legacy"; fi
}
TOKEN_BIN="${TOKEN_BIN:-$(guest_bin token)}"
AMM_BIN="${AMM_BIN:-$(guest_bin amm)}"
TWAP_BIN="${TWAP_BIN:-$(guest_bin twap_oracle)}"
# The deployed faucet and token header ids determine the mint-authority PDA.
MINT_AUTHORITY_BIN="${MINT_AUTHORITY_BIN:-$(guest_bin token_mint_authority)}"
STABLECOIN_BIN="${STABLECOIN_BIN:-$(guest_bin stablecoin)}"
NFT_BIN="${NFT_BIN:-$(guest_bin nft)}"

# --- IDLs ---
TOKEN_IDL="artifacts/token-idl.json"
AMM_IDL="artifacts/amm-idl.json"
# The faucet IDL — not used by this setup, but the follow-up faucet e2e test reads it.
MINT_AUTHORITY_IDL="artifacts/token_mint_authority-idl.json"
STABLECOIN_IDL="artifacts/stablecoin-idl.json"
TWAP_IDL="artifacts/twap_oracle-idl.json"

# --- Token metadata ---
TOKEN_A_NAME="TOKEN A"; TOKEN_A_SYMBOL="TKA"; TOKEN_A_SUPPLY="1000000000000000000000"; TOKEN_A_DECIMALS=18
TOKEN_B_NAME="TOKEN B"; TOKEN_B_SYMBOL="TKB"; TOKEN_B_SUPPLY="1000000000000000000000"; TOKEN_B_DECIMALS=18
TOKEN_C_NAME="TOKEN C"; TOKEN_C_SYMBOL="TKC"; TOKEN_C_SUPPLY="1000000000000000000000"; TOKEN_C_DECIMALS=18
# Token D is the "custom" token: created on-chain but NOT written to the token config.
TOKEN_D_NAME="TOKEN D"; TOKEN_D_SYMBOL="TKD"; TOKEN_D_SUPPLY="1000000000000000000000"; TOKEN_D_DECIMALS=18
# The stablecoin's collateral. Dedicated rather than reusing A-D so the AMM tests'
# balances are untouched; faucet-mintable like the others so any test account can
# fund a position.
COLLATERAL_NAME="COLLATERAL"; COLLATERAL_SUPPLY="1000000000000000000000"

# --- Stablecoin ---
DEPLOY_STABLECOIN="${DEPLOY_STABLECOIN-1}"
# Explicit smoke-test fixtures in raw stablecoin atomic units. These small limits
# exercise bounded borrowing; they are not deployment recommendations. Operators
# invoking scripts/deploy-stablecoin.sh directly must choose both limits.
STABLECOIN_MINIMUM_DEBT_AMOUNT="${STABLECOIN_MINIMUM_DEBT_AMOUNT:-10}"
STABLECOIN_DEBT_CEILING="${STABLECOIN_DEBT_CEILING:-1000000}"

# --- Pool inputs ---
# clock_core::clock_actor(): a fixed account holding state only under the clock
# program. Its id changes between LEZ versions; the clock program is read from chain.
CLOCK_ACCOUNT="${CLOCK_ACCOUNT:-4BdcjoXkq786TMWcBGGHqcxeLYMZmn17rL4eM9ZyRWNT}"
POOL_TOKEN_A_AMOUNT="10000"
POOL_TOKEN_B_AMOUNT="10000"
# Swap fee (basis points), set at `initialize` in the AMM config and copied into each
# pool the namespace creates.
SWAP_FEE_BPS="1"
# Protocol fee as a fraction of the swap fee (basis points), set and copied the same way.
# On each swap, this % of the swap fee is diverted to the instance's protocol-fee holding;
# the rest stays with LPs. 0 = no protocol fee.
PROTOCOL_FEE_BPS="0"
POOL_DEADLINE="18446744073709551615"

# Where the UI token config is written for TESTS ONLY (git-ignored). This is
# deliberately NOT apps/amm/amm-tokens.json — that file is your personal local
# config with your own accounts. Tests stay fully isolated: pass this path as
# TOKENS_CONFIG when launching the UI for a test run.
TOKENS_CONFIG_OUT="apps/amm/tests/testnet/amm-tokens.json"

# Where the UI known-pools config is written (git-ignored, tests only). Pass this
# path as AMM_POOLS_CONFIG when launching the UI; the Pools page renders one row
# per entry. More seeded pools = more entries here, no app change.
POOLS_CONFIG_OUT="apps/amm/tests/testnet/amm-pools.json"

# Single-file multi-network registry (git-ignored, tests only) — the same tokens
# and pools in the remote-registry shape, so the
# AMM_REGISTRY_URL path can be exercised against this local sequencer without
# hosting anything (point AMM_REGISTRY_URL at this file via a file:// URL).
REGISTRY_CONFIG_OUT="apps/amm/tests/testnet/amm-registry.json"

# Isolated custom-token store for TESTS ONLY (git-ignored). Pass this path as
# CUSTOM_TOKEN_CONFIG when launching the UI so custom-token.mjs controls it instead of
# the app's default per-user store. Initialized empty so a test run starts clean.
CUSTOM_TOKEN_CONFIG_OUT="apps/amm/tests/testnet/custom-tokens.json"

# Faucet manifest for the faucet-swap UI test (git-ignored, tests only). Everything
# apps/amm/tests/faucet-swap.mjs needs to (a) submit a FaucetMint via spel and (b)
# drive the swap from the freshly-funded holder2 account: program ids, IDL paths,
# the actors the claim declares, and the fee payer. Written at the end from the
# derived values.
FAUCET_MANIFEST_OUT="apps/amm/tests/testnet/faucet.json"

# Token D's definition id for the custom-token UI test (git-ignored, tests only).
# The test reads the id from here rather than from a wallet label: labels are only
# valid for the wallet that ran the setup (see restore_test_wallet).
CUSTOM_TOKEN_MANIFEST_OUT="apps/amm/tests/testnet/custom-token-manifest.json"

# Stablecoin deployment manifest (git-ignored, tests only): program ids, the engine,
# stablecoin definition and surplus holding, the collateral token and the oracle's
# accounts. Written by scripts/deploy-stablecoin.sh.
STABLECOIN_MANIFEST_OUT="apps/amm/tests/testnet/stablecoin.json"
DEPLOY_STABLECOIN_SCRIPT="$REPO_ROOT/scripts/deploy-stablecoin.sh"

###############################################################################
# Helpers
###############################################################################

BOLD=$'\033[1m'; DIM=$'\033[2m'; RED=$'\033[31m'; GRN=$'\033[32m'; YEL=$'\033[33m'; CYN=$'\033[36m'; RST=$'\033[0m'

# Diagnostics go to STDERR so a function can return a VALUE on stdout without its
# own progress output being captured with it -- `deploy_program` prints the header
# id, and its caller discards that with `>/dev/null`. When these wrote to stdout
# that redirect swallowed the whole transaction log too, hiding real failures.
hr()  { printf '%s\n' "${DIM}────────────────────────────────────────────────────────────────────────${RST}" >&2; }
log() { printf '%s\n' "$*" >&2; }
sec() { hr; printf '%s\n' "${BOLD}${CYN}==> $*${RST}" >&2; hr; }
kv()  { printf '  %-22s %s\n' "$1" "$2" >&2; }
die() { printf '%s\n' "${RED}✗ $*${RST}" >&2; exit 1; }

require_cmd() { command -v "$1" >/dev/null 2>&1 || die "required command not found on PATH: $1"; }
require_file(){ [ -f "$1" ] || die "required file not found: $1 (cwd=$(pwd))"; }

# Run a transaction command, streaming its output live, then assert it landed.
# spel's exit code says so (0 changed state; 2 refused in simulation or included as a
# no-op); the wallet prints a confirmation marker.
#   run_tx <strict|soft> "<description>" -- <cmd> [args...]
run_tx() {
  local mode="$1"; shift
  local desc="$1"; shift
  [ "$1" = "--" ] && shift

  sec "TX: $desc"
  log "${DIM}\$ $*${RST}"
  local tmp; tmp="$(mktemp)"

  set +e
  "$@" 2>&1 | tee "$tmp" >&2
  local rc=${PIPESTATUS[0]}
  set -e

  if [ "$rc" -ne 0 ]; then
    rm -f "$tmp"
    die "command exited with status $rc — $desc"
  fi

  if [ "$1" = spel ] || grep -q "Transaction is included in block" "$tmp"; then
    log "${GRN}✅ CONFIRMED — included in a block: ${desc}${RST}"
    rm -f "$tmp"
    return 0
  fi

  rm -f "$tmp"
  if [ "$mode" = "soft" ]; then
    log "${YEL}⚠ no 'Transaction is included in block' marker for: ${desc}"
    log "  (continuing — verify manually)${RST}"
    return 0
  fi
  die "NOT CONFIRMED — expected 'Transaction is included in block' for: $desc"
}

# Read-only inspection of an account's state under one program (no confirmation check).
#   inspect <idl> <program_id> <account>
inspect() {
  local idl="$1" program="$2" addr="$3"
  sec "INSPECT: $addr@$program"
  log "${DIM}\$ spel --idl $idl --program $program inspect $addr@$program${RST}"
  spel --idl "$idl" --program "$program" inspect "$addr@$program"
}

# One field of an account's state under one program, via jq.
#   state_field <idl> <program_id> <account> <jq filter>
state_field() {
  spel --idl "$1" --program "$2" inspect "$3@$2" 2>/dev/null | jq -r "$4"
}

# An upper bound on how many 96 KiB segments a binary splits into. The wallet chunks
# the user ELF inside the .bin, not the file, so the exact count comes from a dry run
# (see deploy_program).
MAX_SEGMENT_DATA_LEN=98304
segment_count() {
  local bin="$1" size
  size="$(wc -c < "$bin" | tr -d ' ')"
  [ "$size" -gt 0 ] || die "program binary is empty: $bin"
  printf '%s' $(( (size + MAX_SEGMENT_DATA_LEN - 1) / MAX_SEGMENT_DATA_LEN ))
}

# Deploy one program and echo its account id (the header account's).
#
# Since LEZ v0.2.5 deployment is ordinary program execution against the `program_loader`
# pseudo-program: upload one write-once segment account per chunk, then create a header
# pointing at the chain. The header's account id IS the program's address from then on --
# there is nothing to derive from the binary any more.
#
# Segments are write-once and the flow is not resumable: if this fails partway, the
# segments it did land stay claimed and re-running with the same labels fails.
# FORCE_BOOTSTRAP=1 does NOT recover from that (see restore_test_wallet: a re-restore
# against a used chain moves every label to fresh keys). Recovery is to reset the CHAIN
# (for a local sequencer: stop it, delete its rocksdb-* store, restart so genesis
# re-applies) and run the setup again.
#
# Account arguments are `CliAccountMention`s, whose grammar is `Public/<id>` or `Private/<id>`
# -- a BARE base58 id fails to parse as an id and is silently retried as a LABEL, so it dies
# with "No account found for label `<id>`". Hence the `Public/` prefixes below. (`acct_id`
# deliberately returns the bare form; spel's `--program` wants that one.)
# The segment accounts `${name}-seg-1` .. `${name}-seg-<n>`, as wallet mentions.
segment_mentions() {
  local name="$1" n="$2" i id
  for i in $(seq 1 "$n"); do
    id="$(acct_id "${name}-seg-${i}")" || die "missing account label: ${name}-seg-${i}"
    printf 'Public/%s\n' "$id"
  done
}

deploy_program() {
  local name="$1" bin="$2" header n exact out line segs=()
  [ -f "$bin" ] || die "program binary not found: $bin (run 'make build-programs')"
  header="$(acct_id "${name}-header")" || die "missing account label: ${name}-header"
  n="$(segment_count "$bin")"
  [ "$n" -le "$DEPLOY_SEGMENT_SLOTS" ] \
    || die "$name needs $n segments but only $DEPLOY_SEGMENT_SLOTS labels are reserved; raise DEPLOY_SEGMENT_SLOTS"
  # A dry run with the upper bound either passes or names the exact count. The wallet
  # refuses a wrong count before uploading anything.
  while IFS= read -r line; do segs+=("$line"); done < <(segment_mentions "$name" "$n")
  out="$(wallet program-loader deploy --dry-run --elf "$bin" --header "Public/$header" \
           --segments "${segs[@]}" --immutable --payer "Public/$DEPLOY_PAYER" 2>&1 || true)"
  exact="$(printf '%s' "$out" | sed -n 's/.*splits into \([0-9][0-9]*\) segment.*/\1/p' | head -1)"
  if [ -n "$exact" ]; then
    n="$exact"
    segs=()
    while IFS= read -r line; do segs+=("$line"); done < <(segment_mentions "$name" "$n")
  fi
  log "${DIM}  $bin -> $n segment(s), header ${header}${RST}"
  run_tx strict "deploy $name program" -- wallet program-loader deploy \
    --elf "$bin" --header "Public/$header" --segments "${segs[@]}" --immutable \
    --payer "Public/$DEPLOY_PAYER"
  printf '%s' "$header"
}

# Compute the faucet's mint-authority PDA (base58) for one token program, from both
# programs' account ids. Delegates to the token_mint_authority `mint_authority`
# example. PDAs derive from the deployed headers' account ids, not the binaries'
# ImageIDs, so this is stable across rebuilds — but changes if either program is
# deployed to a different header.
#   mint_authority_pda <faucet_program_id> <token_program_id>
mint_authority_pda() {
  local program="$1" token_program="$2" out pda
  out="$(RISC0_DEV_MODE=1 RISC0_SKIP_BUILD=1 cargo run -q -p token_mint_authority_program \
           --example mint_authority -- "$program" "$token_program" 2>&1)" \
    || { echo "$out" >&2; die "mint_authority example failed for $program"; }
  # The example prints a line like:  base58: <account id>
  pda="$(printf '%s' "$out" | awk -F'base58:[[:space:]]*' 'NF>1 {print $2; exit}' \
           | grep -oE '[1-9A-HJ-NP-Za-km-z]{32,44}' | head -n1 || true)"
  [ -n "$pda" ] || { echo "$out" >&2; die "could not parse base58 mint-authority PDA from example output"; }
  printf '%s' "$pda"
}

# Compute the faucet's per-(claimant, definition) allowance PDA (base58). Delegates
# to the token_mint_authority `faucet_allowance` example. This is the rate-limit
# account a FaucetMint claims or updates, and an actor the claim must declare.
#   mint_allowance_pda <faucet_program_id> <token_program_id> <claimant> <definition>
mint_allowance_pda() {
  local program="$1" token_program="$2" recipient="$3" definition="$4" out pda
  out="$(RISC0_DEV_MODE=1 RISC0_SKIP_BUILD=1 cargo run -q -p token_mint_authority_program \
           --example faucet_allowance -- "$program" "$token_program" "$recipient" "$definition" 2>&1)" \
    || { echo "$out" >&2; die "faucet_allowance example failed for $program"; }
  pda="$(printf '%s' "$out" | awk -F'base58:[[:space:]]*' 'NF>1 {print $2; exit}' \
           | grep -oE '[1-9A-HJ-NP-Za-km-z]{32,44}' | head -n1 || true)"
  [ -n "$pda" ] || { echo "$out" >&2; die "could not parse base58 mint-allowance PDA from example output"; }
  printf '%s' "$pda"
}

# Prints an account's native balance (`wallet account get` prints `Balance <n>, nonce
# <n>`), or nothing if the read fails. Careful with `set -euo pipefail` here: a `grep`
# that matches nothing exits 1, which pipefail promotes to the whole pipeline and
# `set -e` turns into an aborted run. `sed` alone always exits 0, and the read itself
# is tolerated with `|| true`.
native_balance() {
  local out
  out="$(wallet account get -a "Public/$1" 2>/dev/null || true)"
  printf '%s' "$out" | sed -n 's/^Balance \([0-9][0-9]*\).*/\1/p' | head -1
}

# Resolve a wallet account id (bare base58) from its label. Deterministic under
# the test mnemonic. Returns non-zero if the label isn't registered yet.
acct_id() {
  local label="$1" out
  out="$(wallet account id --account-id "$label" 2>/dev/null)" || return 1
  printf '%s' "$out" | grep -oE '[1-9A-HJ-NP-Za-km-z]{32,44}' | head -n1
}

# Restore the isolated test wallet from the fixed mnemonic. `restore-keys`
# REWRITES storage (safe here — it's a throwaway test home). Only the key
# material is restored here; account registration is a separate idempotent step
# (ensure_accounts) so adding a label doesn't require a full re-restore.
#
# Labels are only deterministic on a FRESH chain. restore-keys brings back every key
# the chain already knows, unlabelled, and ensure_accounts then labels the NEXT free
# keys -- so re-restoring against a chain that already holds this setup's state
# silently moves every label to a different account. Reset the chain before a re-restore.
restore_test_wallet() {
  sec "Bootstrap deterministic test wallet"
  kv "wallet home" "$TEST_WALLET_HOME"
  mkdir -p "$TEST_WALLET_HOME"

  # The sequencer + poll config is written by write_wallet_config() before this
  # runs. The wallet takes its password from LEE_WALLET_PASSWORD (exported above), so
  # stdin carries only the recovery phrase, and --yes skips the overwrite prompt.
  #
  # A failed restore must not cost the labelled wallet: without storage.json the next
  # run re-restores, and against a used chain that moves the labels (see above).
  local backup="$TEST_WALLET_HOME/storage.json.pre-restore"
  if [ -f "$TEST_WALLET_HOME/storage.json" ]; then
    mv "$TEST_WALLET_HOME/storage.json" "$backup"
  fi
  rm -f "$TEST_WALLET_HOME/statistics.json" "$TEST_WALLET_HOME/storage.nullifiers"
  log "${DIM}\$ printf '<mnemonic>\\n' | wallet restore-keys --depth $TEST_WALLET_DEPTH --yes${RST}"
  if ! printf '%s\n' "$TEST_MNEMONIC" | wallet restore-keys --depth "$TEST_WALLET_DEPTH" --yes; then
    [ -f "$backup" ] && mv "$backup" "$TEST_WALLET_HOME/storage.json"
    die "wallet restore-keys failed"
  fi
  rm -f "$backup"
}

# Register the deterministic accounts, in ACCOUNT_LABELS order. Idempotent —
# skips accounts that already resolve, so newly-appended labels (e.g. token-c-*)
# are created on an existing wallet WITHOUT re-restoring keys. Their ids stay
# deterministic because they're appended after the pre-existing accounts.
ensure_accounts() {
  sec "Ensure deterministic test accounts"
  local label
  for label in "${ACCOUNT_LABELS[@]}"; do
    if acct_id "$label" >/dev/null 2>&1; then
      kv "exists" "$label"
    else
      log "${DIM}\$ wallet account new public --label $label${RST}"
      wallet account new public --label "$label" \
        || die "failed to create account: $label (try FORCE_BOOTSTRAP=1 to re-restore)"
    fi
  done
}

# Write the wallet config (LEZ v0.4 schema: one `sequencer` object). Written
# directly, which also replaces a stale config in an older schema the wallet can't
# deserialize. The widened poll window (see TEST_SEQ_* above) is baked in here. Runs
# on every setup, before any wallet command reads config.
write_wallet_config() {
  local addr="${TEST_SEQUENCER_ADDR:-http://127.0.0.1:3040}"
  sec "Write wallet config"
  mkdir -p "$TEST_WALLET_HOME"
  kv "sequencer_addr"         "$addr"
  kv "seq_tx_poll_max_blocks" "$TEST_SEQ_TX_POLL_MAX_BLOCKS"
  kv "seq_poll_timeout"       "$TEST_SEQ_POLL_TIMEOUT"
  cat > "$TEST_WALLET_HOME/wallet_config.json" <<JSON
{
  "sequencer": { "sequencer_addr": "$addr" },
  "seq_poll_timeout": "$TEST_SEQ_POLL_TIMEOUT",
  "seq_tx_poll_max_blocks": $TEST_SEQ_TX_POLL_MAX_BLOCKS,
  "seq_poll_max_retries": 5,
  "seq_block_poll_max_amount": 100
}
JSON
}

###############################################################################
# 0. Preflight + wallet bootstrap
###############################################################################
sec "Preflight"
case "$DEPLOY_STABLECOIN" in
  0|1) ;;
  *) die "DEPLOY_STABLECOIN must be 0 or 1" ;;
esac
require_cmd wallet
require_cmd spel
require_cmd cargo
require_cmd jq
require_file "$TOKEN_BIN"; require_file "$AMM_BIN"; require_file "$TWAP_BIN"; require_file "$MINT_AUTHORITY_BIN"
require_file "$NFT_BIN"
require_file "$TOKEN_IDL"; require_file "$AMM_IDL"; require_file "$MINT_AUTHORITY_IDL"
if [ "$DEPLOY_STABLECOIN" = "1" ]; then
  require_file "$DEPLOY_STABLECOIN_SCRIPT"
  require_file "$STABLECOIN_BIN"; require_file "$STABLECOIN_IDL"; require_file "$TWAP_IDL"
fi
kv "repo root"        "$REPO_ROOT"
kv "token bin" "$TOKEN_BIN"; kv "amm bin" "$AMM_BIN"; kv "twap bin" "$TWAP_BIN"
kv "mint-authority bin" "$MINT_AUTHORITY_BIN"; kv "nft bin" "$NFT_BIN"
if [ "$DEPLOY_STABLECOIN" = "1" ]; then kv "stablecoin bin" "$STABLECOIN_BIN"; fi

# Decide whether keys need restoring from the key material (storage.json), NOT the
# home dir — write_wallet_config below creates the dir, so a dir check would always
# read as "already bootstrapped".
NEEDS_KEY_RESTORE=0
if [ ! -f "$TEST_WALLET_HOME/storage.json" ] || [ "${FORCE_BOOTSTRAP:-0}" = "1" ]; then
  NEEDS_KEY_RESTORE=1
fi

# Write the wallet config FIRST so every wallet command below can read it
# (and any stale old-format config is replaced). Also sets the sequencer + widened
# poll window.
write_wallet_config

if [ "$NEEDS_KEY_RESTORE" = "1" ]; then
  restore_test_wallet
else
  kv "test wallet" "reusing $TEST_WALLET_HOME (FORCE_BOOTSTRAP=1 to re-restore keys)"
fi
# Always register accounts — creates any newly-added labels (e.g. token-c-*) on
# an existing wallet without a full key re-restore.
ensure_accounts

###############################################################################
# 1. Resolve the deterministic test accounts
###############################################################################
sec "Resolve deterministic test accounts (from the test mnemonic)"
TOKEN_A_DEF="$(acct_id token-a-def)"        || die "token-a-def not registered — run with FORCE_BOOTSTRAP=1"
TOKEN_A_HOLDING="$(acct_id token-a-holding)" || die "token-a-holding not registered"
TOKEN_B_DEF="$(acct_id token-b-def)"        || die "token-b-def not registered"
TOKEN_B_HOLDING="$(acct_id token-b-holding)" || die "token-b-holding not registered"
USER_HOLDING_LP="$(acct_id lp-holding)"     || die "lp-holding not registered"
TOKEN_C_DEF="$(acct_id token-c-def)"        || die "token-c-def not registered"
TOKEN_C_HOLDING="$(acct_id token-c-holding)" || die "token-c-holding not registered"
TOKEN_D_DEF="$(acct_id token-d-def)"        || die "token-d-def not registered"
TOKEN_D_HOLDING="$(acct_id token-d-holding)" || die "token-d-holding not registered"
# "Token A Holder 2" — the faucet recipient/signer and its (initially empty) token A holding.
HOLDER2="$(acct_id holder2)"                 || die "holder2 not registered — run with FORCE_BOOTSTRAP=1"
HOLDER2_A_HOLDING="$(acct_id holder2-a-holding)" || die "holder2-a-holding not registered"
# `amm-owner` signs initialize — the AMM instance's namespace owner.
AMM_OWNER="$(acct_id amm-owner)"            || die "amm-owner not registered"
COLLATERAL_DEF="$(acct_id collateral-def)"         || die "collateral-def not registered"
COLLATERAL_HOLDING="$(acct_id collateral-holding)" || die "collateral-holding not registered"
STABLECOIN_ADMIN_ID="$(acct_id stablecoin-admin)"  || die "stablecoin-admin not registered"
STABLECOIN_ORACLE_SOURCE_ID="$(acct_id stablecoin-oracle-source)" || die "stablecoin-oracle-source not registered"
for v in TOKEN_A_DEF TOKEN_A_HOLDING TOKEN_B_DEF TOKEN_B_HOLDING USER_HOLDING_LP TOKEN_C_DEF TOKEN_C_HOLDING TOKEN_D_DEF TOKEN_D_HOLDING HOLDER2 HOLDER2_A_HOLDING AMM_OWNER COLLATERAL_DEF COLLATERAL_HOLDING STABLECOIN_ADMIN_ID STABLECOIN_ORACLE_SOURCE_ID; do
  [ -n "${!v}" ] || die "failed to resolve account id for $v"
done

# Derived roles: the holding accounts sign creation and seed the pool; the AMM
# authority is the A holding. Mint authority is deliberately NOT the holding — it's
# the faucet PDA, set in step 3 once the faucet and token header ids are known.
AMM_AUTHORITY="$TOKEN_A_HOLDING"
# Namespace of the AMM instance: `amm-owner` signs initialize; the all-zero nonce is
# its default instance. The config PDA (below) is derived from (AMM_OWNER, AMM_NONCE).
AMM_NONCE="0000000000000000000000000000000000000000000000000000000000000000"
USER_HOLDING_A="$TOKEN_A_HOLDING"; USER_HOLDING_B="$TOKEN_B_HOLDING"

kv "token-a-def"     "$TOKEN_A_DEF"
kv "token-a-holding" "$TOKEN_A_HOLDING"
kv "token-b-def"     "$TOKEN_B_DEF"
kv "token-b-holding" "$TOKEN_B_HOLDING"
kv "lp-holding"      "$USER_HOLDING_LP"
kv "token-c-def"     "$TOKEN_C_DEF"
kv "token-c-holding" "$TOKEN_C_HOLDING"
kv "token-d-def"     "$TOKEN_D_DEF"
kv "token-d-holding" "$TOKEN_D_HOLDING"
kv "holder2"         "$HOLDER2"
kv "holder2-a-holding" "$HOLDER2_A_HOLDING"
kv "amm-owner"       "$AMM_OWNER"
kv "collateral-def"  "$COLLATERAL_DEF"
kv "collateral-holding" "$COLLATERAL_HOLDING"
kv "stablecoin-admin" "$STABLECOIN_ADMIN_ID"
kv "stablecoin-oracle-source" "$STABLECOIN_ORACLE_SOURCE_ID"

###############################################################################
# 2. Deploy programs
###############################################################################
# The payer for every fee: deploys (header and segment accounts are freshly claimed
# and hold no balance), the spel calls below (--fee-payer), and the funding of the
# UI-signing accounts.
#
# The default is the account the LEZ debug genesis funds (7VDm7YRP…, the first of the
# LEZ Makefile's TEST_ACCOUNT_SECRETS), imported into the test wallet from its secret.
# Imported keys are outside the mnemonic's key tree, so this doesn't move any label,
# and re-importing is a no-op. Against another chain, set TEST_DEPLOY_PAYER to a funded
# account already in the test wallet (or TEST_DEPLOY_PAYER_SECRET to import one).
DEBUG_GENESIS_SECRET="10a26a9aec7d34b82364eeae45c5294dbb0a764b000b94eeb9b58511dc487c4d"
DEBUG_GENESIS_ACCOUNT="7VDm7YRPvimbZgCzuFqCGf6RwPsTV3XY5W9DzT71oain"
sec "Deploy payer"
if [ -n "${TEST_DEPLOY_PAYER:-}" ] && [ -z "${TEST_DEPLOY_PAYER_SECRET:-}" ]; then
  DEPLOY_PAYER="$TEST_DEPLOY_PAYER"
else
  log "${DIM}\$ wallet account import public --secret <secret>${RST}"
  DEPLOY_PAYER="$(wallet account import public --secret "${TEST_DEPLOY_PAYER_SECRET:-$DEBUG_GENESIS_SECRET}" \
                    | grep -oE '[1-9A-HJ-NP-Za-km-z]{32,44}' | head -n1)" \
    || die "could not import the deploy payer's secret"
  [ -z "${TEST_DEPLOY_PAYER_SECRET:-}" ] && [ "$DEPLOY_PAYER" != "$DEBUG_GENESIS_ACCOUNT" ] \
    && die "imported $DEPLOY_PAYER, expected the debug genesis account $DEBUG_GENESIS_ACCOUNT"
fi
kv "payer" "$DEPLOY_PAYER"
kv "balance" "$(native_balance "$DEPLOY_PAYER")"

deploy_program token          "$TOKEN_BIN"          >/dev/null
deploy_program amm            "$AMM_BIN"            >/dev/null
deploy_program twap           "$TWAP_BIN"           >/dev/null
deploy_program mint-authority "$MINT_AUTHORITY_BIN" >/dev/null
deploy_program nft            "$NFT_BIN"            >/dev/null
if [ "$DEPLOY_STABLECOIN" = "1" ]; then
  deploy_program stablecoin "$STABLECOIN_BIN" >/dev/null
fi

###############################################################################
# 3. Program IDs
###############################################################################
# A program is addressed by its deployed `ProgramHeader` account, so its id is just
# the header account this script created and deployed into -- base58, like any other
# account id, and stable across guest rebuilds.
sec "Program IDs (the deployed header accounts)"
TOKEN_PID="$(acct_id token-header)";                     kv "token program id"          "$TOKEN_PID"
AMM_PID="$(acct_id amm-header)";                         kv "amm program id"            "$AMM_PID"
TWAP_PID="$(acct_id twap-header)";                       kv "twap program id"           "$TWAP_PID"
MINT_AUTHORITY_PID="$(acct_id mint-authority-header)";   kv "mint-authority program id" "$MINT_AUTHORITY_PID"
NFT_PID="$(acct_id nft-header)";                         kv "nft program id"            "$NFT_PID"
if [ "$DEPLOY_STABLECOIN" = "1" ]; then
  STABLECOIN_PID="$(acct_id stablecoin-header)";         kv "stablecoin program id"     "$STABLECOIN_PID"
fi

# The faucet's mint-authority PDA for this token program. Every faucet token's
# definition sets its mint_authority to this PDA, so afterwards only the faucet — via
# its PDA seeds — can mint more.
MINT_AUTHORITY_PDA="$(mint_authority_pda "$MINT_AUTHORITY_PID" "$TOKEN_PID")"
kv "faucet mint-authority PDA" "$MINT_AUTHORITY_PDA"
TOKEN_A_MINT_AUTH="$MINT_AUTHORITY_PDA"; TOKEN_B_MINT_AUTH="$MINT_AUTHORITY_PDA"
TOKEN_C_MINT_AUTH="$MINT_AUTHORITY_PDA"; TOKEN_D_MINT_AUTH="$MINT_AUTHORITY_PDA"

# The faucet-swap test's FaucetMint needs holder2's per-(claimant, token A) allowance
# PDA — the rate-limit account it claims on first mint. Derived here (claimant=holder2,
# definition=token A) so the test can pass it straight to spel without touching cargo.
HOLDER2_ALLOWANCE_PDA="$(mint_allowance_pda "$MINT_AUTHORITY_PID" "$TOKEN_PID" "$HOLDER2" "$TOKEN_A_DEF")"

# The clock's program, read from the chain: spel names an actor as <account>@<program>.
CLOCK_PROGRAM="$(spel inspect "$CLOCK_ACCOUNT" 2>/dev/null | jq -r 'keys[0] // empty')"
[ -n "$CLOCK_PROGRAM" ] || die "no clock state at $CLOCK_ACCOUNT — is CLOCK_ACCOUNT right for this LEZ version?"
CLOCK_ACTOR="$CLOCK_ACCOUNT@$CLOCK_PROGRAM"
kv "clock actor" "$CLOCK_ACTOR"
kv "holder2 allowance PDA" "$HOLDER2_ALLOWANCE_PDA"

###############################################################################
# 4. Create token definitions (mint supply to the holding accounts)
###############################################################################
# The definition's token actor is the root; the definition and the holding both sign,
# since each is a fresh actor the call initializes.
#   create_token <name> <supply> <definition> <holding> <mint_authority>
create_token() {
  run_tx strict "create fungible definition: $1" -- \
    spel --idl "$TOKEN_IDL" --program "$TOKEN_PID" --fee-payer "$DEPLOY_PAYER" send \
      --root "$3" --signer "$3" --signer "$4" -- new-definition \
      --name "$1" --total-supply "$2" --mint-authority "$5" --holding "$4"
}
create_token "$TOKEN_A_NAME" "$TOKEN_A_SUPPLY" "$TOKEN_A_DEF" "$TOKEN_A_HOLDING" "$TOKEN_A_MINT_AUTH"
create_token "$TOKEN_B_NAME" "$TOKEN_B_SUPPLY" "$TOKEN_B_DEF" "$TOKEN_B_HOLDING" "$TOKEN_B_MINT_AUTH"
# Token C has no seeded pool — the create-pool UI test creates the A/C pool.
create_token "$TOKEN_C_NAME" "$TOKEN_C_SUPPLY" "$TOKEN_C_DEF" "$TOKEN_C_HOLDING" "$TOKEN_C_MINT_AUTH"
# Token D is deliberately LEFT OUT of the token config below — the custom-token UI
# test pastes its id to add it as a custom token. Its definition must exist on-chain
# so the app can resolve it.
create_token "$TOKEN_D_NAME" "$TOKEN_D_SUPPLY" "$TOKEN_D_DEF" "$TOKEN_D_HOLDING" "$TOKEN_D_MINT_AUTH"

###############################################################################
# 5. Verify token definitions & holdings
###############################################################################
for _acct in "$TOKEN_A_DEF" "$TOKEN_A_HOLDING" "$TOKEN_B_DEF" "$TOKEN_B_HOLDING" \
             "$TOKEN_C_DEF" "$TOKEN_C_HOLDING" "$TOKEN_D_DEF" "$TOKEN_D_HOLDING"; do
  inspect "$TOKEN_IDL" "$TOKEN_PID" "$_acct"
done
unset _acct

###############################################################################
# 6. Derive AMM PDAs from the program ids + token pair
###############################################################################
sec "Deriving AMM PDAs (amm_pdas example)"
log "${DIM}\$ cargo run -q -p amm_program --example amm_pdas -- $AMM_PID $AMM_OWNER $TWAP_PID $TOKEN_A_DEF $TOKEN_B_DEF${RST}"
PDAS="$(RISC0_DEV_MODE=1 RISC0_SKIP_BUILD=1 cargo run -q -p amm_program --example amm_pdas -- \
          "$AMM_PID" "$AMM_OWNER" "$TWAP_PID" "$TOKEN_A_DEF" "$TOKEN_B_DEF")"
printf '%s\n' "$PDAS"

pda() { printf '%s' "$PDAS" | awk -v k="$1" '$1==k {print $2; exit}'; }
CONFIG="$(pda config)"
POOL="$(pda pool)"
VAULT_A="$(pda vault_a)"
VAULT_B="$(pda vault_b)"
POOL_LP="$(pda pool_definition_lp)"
LP_LOCK="$(pda lp_lock_holding)"
TICK="$(pda current_tick_account)"
FEE_A="$(pda protocol_fee_a)"
FEE_B="$(pda protocol_fee_b)"

for name in CONFIG POOL VAULT_A VAULT_B POOL_LP LP_LOCK TICK FEE_A FEE_B; do
  [ -n "${!name}" ] || die "failed to parse PDA '$name' from amm_pdas output"
done

sec "Resolved accounts"
kv "config"               "$CONFIG"
kv "pool"                 "$POOL"
kv "vault_a"              "$VAULT_A"
kv "vault_b"              "$VAULT_B"
kv "pool_definition_lp"   "$POOL_LP"
kv "lp_lock_holding"      "$LP_LOCK"
kv "current_tick_account" "$TICK"
kv "protocol_fee_a"       "$FEE_A"
kv "protocol_fee_b"       "$FEE_B"

###############################################################################
# 7. Initialize the AMM
###############################################################################
# The owner's AMM actor creates the namespace's config actor; the owner signs.
AMM_CONFIG_JSON="$(jq -cn --arg token "$TOKEN_PID" --arg twap "$TWAP_PID" --arg authority "$AMM_AUTHORITY" \
  --argjson swap "$SWAP_FEE_BPS" --argjson protocol "$PROTOCOL_FEE_BPS" \
  '{token_program_id: $token, twap_oracle_program_id: $twap, authority: $authority,
    swap_fee_bps: $swap, protocol_fee_bps: $protocol}')"
run_tx strict "initialize AMM config" -- \
  spel --idl "$AMM_IDL" --program "$AMM_PID" --fee-payer "$DEPLOY_PAYER" send \
    --root "$AMM_OWNER" --signer "$AMM_OWNER" --no-auto-actors --actor "$CONFIG@$AMM_PID" -- \
    initialize --nonce "$AMM_NONCE" --config "$AMM_CONFIG_JSON"

###############################################################################
# 8. Create the pool (seed initial liquidity)
###############################################################################
# The config actor creates the pool. The three user holdings sign: A and B are
# debited, and the LP holding is a fresh actor the token program initializes. The
# call reaches every actor below, and a public transaction must declare each one.
run_tx strict "create pool + seed liquidity" -- \
  spel --idl "$AMM_IDL" --program "$AMM_PID" --fee-payer "$DEPLOY_PAYER" send \
    --root "$CONFIG@$AMM_PID" \
    --signer "$USER_HOLDING_A" --signer "$USER_HOLDING_B" --signer "$USER_HOLDING_LP" \
    --no-auto-actors \
    --actor "$POOL@$AMM_PID" \
    --actor "$USER_HOLDING_A@$TOKEN_PID" --actor "$USER_HOLDING_B@$TOKEN_PID" \
    --actor "$USER_HOLDING_LP@$TOKEN_PID" \
    --actor "$TOKEN_A_DEF@$TOKEN_PID" --actor "$TOKEN_B_DEF@$TOKEN_PID" \
    --actor "$VAULT_A@$TOKEN_PID" --actor "$VAULT_B@$TOKEN_PID" \
    --actor "$FEE_A@$TOKEN_PID" --actor "$FEE_B@$TOKEN_PID" \
    --actor "$POOL_LP@$TOKEN_PID" --actor "$LP_LOCK@$TOKEN_PID" \
    --actor "$TICK@$TWAP_PID" --actor "$CLOCK_ACTOR" -- \
    new-definition \
      --config "$CONFIG" \
      --definition-token-a-id "$TOKEN_A_DEF" \
      --definition-token-b-id "$TOKEN_B_DEF" \
      --user-holding-a "$USER_HOLDING_A" \
      --user-holding-b "$USER_HOLDING_B" \
      --user-holding-lp "$USER_HOLDING_LP" \
      --token-a-amount "$POOL_TOKEN_A_AMOUNT" \
      --token-b-amount "$POOL_TOKEN_B_AMOUNT" \
      --deadline "$POOL_DEADLINE"

###############################################################################
# 9. Verify the pool
###############################################################################
inspect "$AMM_IDL" "$AMM_PID" "$POOL"
_reserves="$(state_field "$AMM_IDL" "$AMM_PID" "$POOL" '.Pool | "\(.reserve_a) \(.reserve_b)"')"
[ "$_reserves" = "$POOL_TOKEN_A_AMOUNT $POOL_TOKEN_B_AMOUNT" ] \
  || die "pool reserves are '$_reserves', expected '$POOL_TOKEN_A_AMOUNT $POOL_TOKEN_B_AMOUNT'"
unset _reserves

###############################################################################
# 10. Fund the UI-signing accounts so they can pay transaction fees
###############################################################################
# Since LEZ v0.2.5 every public transaction pays a fee. The UI pays it from the fee
# payer chosen in its wallet control -- by default the best-funded public account,
# which here is the deploy payer. Funding the holdings below as well lets any of them
# be chosen as the fee payer, and lets spel sign with them without a separate payer.
#
# This MUST run after section 8: the creating instructions (the token's and the
# pool's `new_definition`) assert their targets equal `Account::default()`, and a
# balance is enough to break that -- permanently, since signing the reverted tx still
# burns the account's nonce.
#
# `holder2-a-holding` is deliberately NOT funded: it holds nothing yet. faucet-swap.mjs
# claims into it, with its signature, which initializes it.
FUND_AMOUNT="${TEST_FUND_AMOUNT:-1000000000000}"
FUND_ACCOUNTS=(token-a-holding token-b-holding token-c-holding token-d-holding lp-holding holder2)

# Idempotent: re-running tops up only what has fallen below the target, so repeated
# setups neither drain the payer nor pile up balance.
fund_account() {
  local label="$1" id bal
  id="$(acct_id "$label")" || die "missing account label: $label"
  bal="$(native_balance "$id")"
  bal="${bal:-0}"
  if [ "$bal" -ge "$FUND_AMOUNT" ] 2>/dev/null; then
    kv "$label" "$id (already funded: $bal)"
    return 0
  fi
  run_tx strict "fund $label for fees" -- wallet auth-transfer send \
    --from "Public/$DEPLOY_PAYER" --to "Public/$id" --amount "$FUND_AMOUNT"
  kv "$label" "$id (funded $FUND_AMOUNT)"
}

sec "Fund UI-signing accounts (native balance for fees)"
kv "from payer" "$DEPLOY_PAYER"
kv "amount each" "$FUND_AMOUNT"
for _acct in "${FUND_ACCOUNTS[@]}"; do
  fund_account "$_acct"
done
unset _acct

###############################################################################
# 11. Write the UI token config from the deterministic accounts
###############################################################################
# NOTE: token D is intentionally NOT written here — it is the "custom" token the
# custom-token.mjs test adds by id, so it must be absent from the known list.
sec "Write UI token config -> $TOKENS_CONFIG_OUT"
cat > "$TOKENS_CONFIG_OUT" <<JSON
[
  {
    "symbol": "$TOKEN_A_SYMBOL",
    "name": "$TOKEN_A_NAME",
    "definitionId": "$TOKEN_A_DEF",
    "holding": "$TOKEN_A_HOLDING",
    "decimals": $TOKEN_A_DECIMALS
  },
  {
    "symbol": "$TOKEN_B_SYMBOL",
    "name": "$TOKEN_B_NAME",
    "definitionId": "$TOKEN_B_DEF",
    "holding": "$TOKEN_B_HOLDING",
    "decimals": $TOKEN_B_DECIMALS
  },
  {
    "symbol": "$TOKEN_C_SYMBOL",
    "name": "$TOKEN_C_NAME",
    "definitionId": "$TOKEN_C_DEF",
    "holding": "$TOKEN_C_HOLDING",
    "decimals": $TOKEN_C_DECIMALS
  }
]
JSON
kv "wrote" "$TOKENS_CONFIG_OUT"

###############################################################################
# 12. Write the UI known-pools config from the seeded pool(s)
###############################################################################
sec "Write UI pools config -> $POOLS_CONFIG_OUT"
# One row per seeded pool: "SYMBOL_A SYMBOL_B POOL_ID DEF_A DEF_B". The swap fee is
# instance-wide (AMM config), not per pool, so it is no longer part of a pool entry.
# Add a line here for each new seeded pool — nothing else (script or app) needs
# to change; the Pools page renders one row per entry generically.
POOL_SPECS=(
  "$TOKEN_A_SYMBOL $TOKEN_B_SYMBOL $POOL $TOKEN_A_DEF $TOKEN_B_DEF"
)

pool_entry() {
  cat <<JSON
  {
    "tokenA": "$1",
    "tokenB": "$2",
    "poolId": "$3",
    "tokenADefinitionId": "$4",
    "tokenBDefinitionId": "$5"
  }
JSON
}

{
  echo "["
  for i in "${!POOL_SPECS[@]}"; do
    [ "$i" -gt 0 ] && echo "  ,"
    # shellcheck disable=SC2086 # deliberate word-split of the spec into fields
    set -- ${POOL_SPECS[$i]}
    pool_entry "$1" "$2" "$3" "$4" "$5"
  done
  echo "]"
} > "$POOLS_CONFIG_OUT"
kv "wrote" "$POOLS_CONFIG_OUT"

###############################################################################
# 11b. Write the single-file registry (for testing the AMM_REGISTRY_URL path)
###############################################################################
sec "Write UI registry config -> $REGISTRY_CONFIG_OUT"
# Same tokens/pools in the remote-registry shape: one "local" network, holding-
# agnostic tokens (the app resolves holdings from the wallet). programIds carry the
# freshly deployed ids so the lone-network rule auto-selects "local" and the app
# adopts its amm program id — no AMM_PROGRAM_ID needed.
{
  cat <<JSON
{
  "name": "AMM local registry",
  "version": "0.1.0",
  "networks": [
    { "id": "local", "name": "Local", "programIds": { "amm": "$AMM_PID", "token": "$TOKEN_PID", "tokenMintAuthority": "$MINT_AUTHORITY_PID" }, "ammConfigId": "$CONFIG" }
  ],
  "tokens": [
    { "network": "local", "symbol": "$TOKEN_A_SYMBOL", "name": "$TOKEN_A_NAME", "definitionId": "$TOKEN_A_DEF" },
    { "network": "local", "symbol": "$TOKEN_B_SYMBOL", "name": "$TOKEN_B_NAME", "definitionId": "$TOKEN_B_DEF" },
    { "network": "local", "symbol": "$TOKEN_C_SYMBOL", "name": "$TOKEN_C_NAME", "definitionId": "$TOKEN_C_DEF" }
  ],
  "pools": [
JSON
  for i in "${!POOL_SPECS[@]}"; do
    [ "$i" -gt 0 ] && echo "    ,"
    # shellcheck disable=SC2086 # deliberate word-split of the spec into fields
    set -- ${POOL_SPECS[$i]}
    cat <<JSON
    { "network": "local", "tokenA": "$1", "tokenB": "$2", "poolId": "$3", "tokenADefinitionId": "$4", "tokenBDefinitionId": "$5" }
JSON
  done
  cat <<JSON
  ]
}
JSON
} > "$REGISTRY_CONFIG_OUT"
kv "wrote" "$REGISTRY_CONFIG_OUT"

###############################################################################
# 13. Initialize the isolated custom-token store (empty)
###############################################################################
sec "Write custom-token store -> $CUSTOM_TOKEN_CONFIG_OUT"
# Initialize the isolated custom-token store empty so a test run starts with no
# custom tokens. custom-token.mjs adds token D by id and clears this again after.
printf '%s\n' "[]" > "$CUSTOM_TOKEN_CONFIG_OUT"
kv "wrote" "$CUSTOM_TOKEN_CONFIG_OUT (empty)"

###############################################################################
# 14. Write the faucet manifest for the faucet-swap UI test
###############################################################################
sec "Write faucet manifest -> $FAUCET_MANIFEST_OUT"
# Everything apps/amm/tests/faucet-swap.mjs needs. A FaucetMint is a call to the
# claimant's (`recipient`) faucet actor, which must sign; its message names the token
# program, `tokenDefinition` and the destination `userHolding`. It declares the
# claimant's `mintAllowance` and the `clock` actor under the faucet program, the
# destination under the faucet program, and the destination, `mintAuthority` and
# `tokenDefinition` under the token program. A destination with no holding yet must
# sign too, so the claim initializes it. Ids rather than binary paths; IDL paths stay
# repo-relative (resolved against the repo root).
cat > "$FAUCET_MANIFEST_OUT" <<JSON
{
  "tokenProgramId": "$TOKEN_PID",
  "tokenIdl": "$TOKEN_IDL",
  "faucetProgramId": "$MINT_AUTHORITY_PID",
  "faucetIdl": "$MINT_AUTHORITY_IDL",
  "recipient": "$HOLDER2",
  "mintAllowance": "$HOLDER2_ALLOWANCE_PDA",
  "userHolding": "$HOLDER2_A_HOLDING",
  "tokenDefinition": "$TOKEN_A_DEF",
  "mintAuthority": "$MINT_AUTHORITY_PDA",
  "clock": "$CLOCK_ACTOR",
  "feePayer": "$DEPLOY_PAYER",
  "tokenASymbol": "$TOKEN_A_SYMBOL",
  "tokenBSymbol": "$TOKEN_B_SYMBOL"
}
JSON
kv "wrote" "$FAUCET_MANIFEST_OUT"

cat > "$CUSTOM_TOKEN_MANIFEST_OUT" <<JSON
{
  "tokenDefinition": "$TOKEN_D_DEF",
  "symbol": "$TOKEN_D_SYMBOL"
}
JSON
kv "wrote" "$CUSTOM_TOKEN_MANIFEST_OUT"

###############################################################################
# 14. Deploy and initialize the stablecoin
###############################################################################
# Delegates to scripts/deploy-stablecoin.sh against the same isolated wallet
# (LEE_WALLET_HOME_DIR is exported above). It creates the collateral token (or
# reuses it on a re-run) with the faucet as mint authority, like the other test
# tokens. The token, twap_oracle and stablecoin programs are already deployed in
# step 2, so it reuses all three, and the deploy payer pays its fees too.
if [ "$DEPLOY_STABLECOIN" = "1" ]; then
  # Keep standalone deployment overrides out of the isolated wallet and its oracle.
  env -u MARKET_PRICE_ORACLE_ID -u DEPLOYMENT_DIR -u STABLECOIN_CHECKPOINT \
  STABLECOIN_ADMIN="$STABLECOIN_ADMIN_ID" \
  STABLECOIN_ORACLE_SOURCE="$STABLECOIN_ORACLE_SOURCE_ID" \
  STABLECOIN_MINIMUM_DEBT_AMOUNT="$STABLECOIN_MINIMUM_DEBT_AMOUNT" \
  STABLECOIN_DEBT_CEILING="$STABLECOIN_DEBT_CEILING" \
  COLLATERAL_DEFINITION="$COLLATERAL_DEF" \
  COLLATERAL_HOLDING="$COLLATERAL_HOLDING" \
  COLLATERAL_NAME="$COLLATERAL_NAME" \
  COLLATERAL_SUPPLY="$COLLATERAL_SUPPLY" \
  COLLATERAL_MINT_AUTHORITY="$MINT_AUTHORITY_PDA" \
  TOKEN_IDL="$TOKEN_IDL" \
  TOKEN_PROGRAM_ID="$TOKEN_PID" \
  STABLECOIN_BIN="$STABLECOIN_BIN" \
  STABLECOIN_IDL="$STABLECOIN_IDL" \
  STABLECOIN_PROGRAM_ID="$STABLECOIN_PID" \
  TWAP_IDL="$TWAP_IDL" \
  TWAP_PROGRAM_ID="$TWAP_PID" \
  FEE_PAYER="$DEPLOY_PAYER" \
  CLOCK_ACCOUNT="$CLOCK_ACCOUNT" \
  STABLECOIN_MANIFEST_OUT="$STABLECOIN_MANIFEST_OUT" \
  REPO_ROOT="$REPO_ROOT" \
    "$DEPLOY_STABLECOIN_SCRIPT" \
    || die "stablecoin deployment failed"
fi

sec "Done"
log "${GRN}✅ Setup complete.${RST}"
kv "AMM program id"            "$AMM_PID"
kv "TWAP program id"           "$TWAP_PID"
kv "mint-authority program id" "$MINT_AUTHORITY_PID"
kv "faucet mint-authority PDA" "$MINT_AUTHORITY_PDA"
kv "pool"                      "$POOL"
if [ "$DEPLOY_STABLECOIN" = "1" ]; then
  kv "stablecoin program id"   "$STABLECOIN_PID"
  kv "collateral definition"   "$COLLATERAL_DEF"
  kv "stablecoin manifest"     "$STABLECOIN_MANIFEST_OUT"
fi
log ""
log "All test tokens' mint_authority is the faucet PDA above — mint more of any of"
log "them through the token-mint-authority program (${DIM}FaucetMint${RST}). A brand-new account"
log "can fund itself this way before swapping."
log ""
log "Launch the UI against the ISOLATED test wallet + test token config:"
log "${YEL}AMM_PROGRAM_ID and AMM_CONFIG_ID are required on this path:${RST} the local"
log "token/pool files carry no program id or namespace, and since LEZ v0.2.5 the AMM's"
log "address is its deployed header account, which no binary can supply. Without them"
log "the app has no AMM instance to derive pool, vault and holding PDAs from —"
log "balances and positions come up empty and swap stays disabled."
log "  ${DIM}LEE_WALLET_HOME_DIR=$TEST_WALLET_HOME \\${RST}"
log "  ${DIM}  AMM_PROGRAM_ID=$AMM_PID \\${RST}"
log "  ${DIM}  AMM_CONFIG_ID=$CONFIG \\${RST}"
log "  ${DIM}  TOKENS_CONFIG=$REPO_ROOT/$TOKENS_CONFIG_OUT \\${RST}"
log "  ${DIM}  AMM_POOLS_CONFIG=$REPO_ROOT/$POOLS_CONFIG_OUT \\${RST}"
log "  ${DIM}  CUSTOM_TOKEN_CONFIG=$REPO_ROOT/$CUSTOM_TOKEN_CONFIG_OUT \\${RST}"
log "  ${DIM}  nix run .#amm-ui${RST}"
log ""
log "Or exercise the remote-registry path against the same sequencer — omit"
log "TOKENS_CONFIG/AMM_POOLS_CONFIG so the local files don't take precedence. No"
log "AMM_PROGRAM_ID: the registry carries the program ids and the app adopts them."
log "  ${DIM}LEE_WALLET_HOME_DIR=$TEST_WALLET_HOME \\${RST}"
log "  ${DIM}  AMM_REGISTRY_URL=file://$REPO_ROOT/$REGISTRY_CONFIG_OUT \\${RST}"
log "  ${DIM}  CUSTOM_TOKEN_CONFIG=$REPO_ROOT/$CUSTOM_TOKEN_CONFIG_OUT \\${RST}"
log "  ${DIM}  nix run .#amm-ui${RST}"
log ""
log "Token D was created ON-CHAIN but left out of the token config (the ${DIM}custom${RST}"
log "token). Its id: ${DIM}$TOKEN_D_DEF${RST}"
log ""
log "Then in another terminal: ${DIM}node apps/amm/tests/swap.mjs${RST}  (swap A/B)"
log "                   or:     ${DIM}node apps/amm/tests/create-pool.mjs${RST}  (create A/C pool)"
log "                   or:     ${DIM}node apps/amm/tests/custom-token.mjs${RST}  (add token D by id)"
log "                   or:     ${DIM}node apps/amm/tests/faucet-swap.mjs${RST}  (faucet-mint TKA to holder2, then swap)"
log ""
log "The faucet-swap test reads ${DIM}$FAUCET_MANIFEST_OUT${RST} and needs ${DIM}spel${RST} +"
log "${DIM}LEE_WALLET_HOME_DIR=$TEST_WALLET_HOME${RST} in its environment (same isolated wallet)."
if [ "$DEPLOY_STABLECOIN" = "1" ]; then
  log ""
  log "Stablecoin: account ids and PDAs are in ${DIM}$STABLECOIN_MANIFEST_OUT${RST}. Point the"
  log "stablecoin module at it with ${DIM}STABLECOIN_PROGRAM_ID=$STABLECOIN_PID${RST}."
fi
