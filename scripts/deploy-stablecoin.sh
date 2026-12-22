#!/usr/bin/env bash
#
# deploy-stablecoin.sh
# --------------------
# Deploy the stablecoin program and bootstrap it on LEZ v0.4.1: collateral token,
# market price oracle and `Initialize`, against whatever sequencer the active `wallet`
# config points at. The same script serves a local sequencer, the AMM test environment
# (setup-amm-testnet.sh calls it) and testnet.
#
# BOOTSTRAP ORDER: the engine's oracle may not exist yet at `Initialize` (spec §3.2),
# but this script creates it first so the controller runs from the start. The price
# quotes the stablecoin definition, a PDA of the stablecoin program, so it is derived
# before the program is initialized.
#
# THE ORACLE IS A KEY: STABLECOIN_ORACLE_SOURCE is a wallet account and a TWAP oracle
# `Key` price source, so its current-tick actor lives on its own account and it signs
# `CreateCurrentTickAccount` and `CreatePriceAccounts`. The price account then holds
# STABLECOIN_ORACLE_INITIAL_PRICE, stamped at creation. Once that is older than
# STABLECOIN_MAXIMUM_ORACLE_PRICE_AGE_MS (default one day, the §8 maximum), the
# controller skips it; borrowing never reads it. To move it, the source sends
# `UpdateCurrentTick`, then anyone sends `RecordTick` and `PublishPrice` to its
# current-tick actor. A production deployment wants an AMM pool as the source.
#
# THE WINDOW: `PublishPrice` refuses when the newest observation is older than four
# sampling intervals (window / 2048 each). On ~15 s blocks that rules out windows under
# about 2 h, so the default is 16,384,000 ms (about 4.5 h, 8 s intervals).
#
# PRICE SCALE: the oracle's price is Q64.64 (1.0 = 2^64), the scale the stablecoin
# reads (spec §4.8). The stablecoin's own rates, ratios and prices are 27-decimal fixed
# point (1.0 = 10^27).
#
# COLLATERAL: with COLLATERAL_HOLDING set, the script creates the collateral token at
# COLLATERAL_DEFINITION, minting its supply to COLLATERAL_HOLDING (both wallet accounts:
# both sign), unless that definition already exists. It deploys the token program first
# unless TOKEN_PROGRAM_ID names a deployed one. Without COLLATERAL_HOLDING it uses an
# existing token, so TOKEN_PROGRAM_ID is required: the stablecoin moves its collateral
# and its own token through one token program.
#
# PROGRAM IDS: a program is addressed by the account id of its deployed header. Each
# deploy here writes the binary to a fresh header and fresh segments, so every run
# deploys a new program with new PDAs. Pass *_PROGRAM_ID to reuse a deployed program
# instead. The stablecoin's header signs `Initialize`, so a reused, uninitialized
# STABLECOIN_PROGRAM_ID needs its key in the wallet. With an initialized one, the
# script skips `Initialize` and only checks the engine.
#
# Prerequisites (managed by you, outside this script):
#   - `wallet`, `spel` (matching the LEZ version this repo pins), `cargo` and `jq` on PATH
#   - the wallet (LEE_WALLET_HOME_DIR) configured and holding the oracle-source and
#     fee-payer accounts, plus the header key when reusing an uninitialized
#     STABLECOIN_PROGRAM_ID. The wallet reads its password from LEE_WALLET_PASSWORD or
#     prompts on a TTY.
#   - a funded fee payer: every transaction is charged, and the fresh deploy accounts
#     hold nothing to pay with
#   - guest binaries built (`make build-programs`) and IDLs present (`make idl`)
#
# Required inputs (base58 account id or wallet account label):
#   STABLECOIN_ADMIN            initial admin; need not sign anything here
#   STABLECOIN_ORACLE_SOURCE    the oracle's Key price source; signs its creation
#                               (or MARKET_PRICE_ORACLE_ID to use an existing price)
#   COLLATERAL_DEFINITION       the fungible collateral token definition
# Required debt limits (raw stablecoin atomic units, exact decimal u128 values):
#   STABLECOIN_MINIMUM_DEBT_AMOUNT   positive minimum debt per position
#   STABLECOIN_DEBT_CEILING          global accrued-debt admission ceiling, >= minimum
# These economic parameters have no defaults. Use freeze to stop all borrowing.
#
# Optional:
#   COLLATERAL_HOLDING          create the collateral token, minting its supply here
#   FEE_PAYER                   funded public wallet account paying every fee;
#                               defaults to STABLECOIN_ADMIN
#   TOKEN_PROGRAM_ID            reuse these deployed programs (header account ids)
#   TWAP_PROGRAM_ID             instead of deploying them
#   STABLECOIN_PROGRAM_ID
#   CLOCK_ACCOUNT               the LEZ clock's account; its program is read on-chain
#
# Usage (from anywhere in the repo):
#   # create (or reuse) a collateral token held by wallet accounts:
#   STABLECOIN_ADMIN=admin STABLECOIN_ORACLE_SOURCE=oracle-source \
#     COLLATERAL_DEFINITION=collateral-def COLLATERAL_HOLDING=collateral-holding \
#     STABLECOIN_MINIMUM_DEBT_AMOUNT=<minimum> STABLECOIN_DEBT_CEILING=<ceiling> \
#     scripts/deploy-stablecoin.sh
#   # use an existing collateral token:
#   STABLECOIN_ADMIN=admin STABLECOIN_ORACLE_SOURCE=oracle-source \
#     COLLATERAL_DEFINITION=<base58> TOKEN_PROGRAM_ID=<base58> \
#     STABLECOIN_MINIMUM_DEBT_AMOUNT=<minimum> STABLECOIN_DEBT_CEILING=<ceiling> \
#     scripts/deploy-stablecoin.sh
#
# Other economic inputs have defaults; see CONFIG below. Each step skips what is
# already on-chain (collateral, oracle accounts, engine), so a re-run with the same
# program ids resumes where a failed run stopped. An existing engine keeps its parameters:
# the manifest records its admin, freeze authority and debt limits, with a warning for each
# that differs from the environment.
#
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="${REPO_ROOT:-$(git -C "$SCRIPT_DIR" rev-parse --show-toplevel 2>/dev/null || (cd "$SCRIPT_DIR/.." && pwd))}"
cd "$REPO_ROOT"

###############################################################################
# CONFIG
###############################################################################

# `make build-programs` writes target/guest/<program>.bin; older per-guest
# `cargo risczero build` output lives under methods/guest/target/.../docker/.
# Prefer the former, fall back to the latter.
guest_bin() {
  local program="$1"
  local shared="target/guest/$program.bin"
  local legacy="programs/$program/methods/guest/target/riscv32im-risc0-zkvm-elf/docker/$program.bin"
  if [ -f "$shared" ] || [ ! -f "$legacy" ]; then printf '%s' "$shared"; else printf '%s' "$legacy"; fi
}

STABLECOIN_BIN="${STABLECOIN_BIN:-$(guest_bin stablecoin)}"
TWAP_BIN="${TWAP_BIN:-$(guest_bin twap_oracle)}"
TOKEN_BIN="${TOKEN_BIN:-$(guest_bin token)}"
STABLECOIN_IDL="${STABLECOIN_IDL:-artifacts/stablecoin-idl.json}"
TWAP_IDL="${TWAP_IDL:-artifacts/twap_oracle-idl.json}"
TOKEN_IDL="${TOKEN_IDL:-artifacts/token-idl.json}"

# Already-deployed programs (header account id or wallet label). Each one set is
# reused instead of deployed.
TOKEN_PROGRAM_ID="${TOKEN_PROGRAM_ID:-}"
TWAP_PROGRAM_ID="${TWAP_PROGRAM_ID:-}"
STABLECOIN_PROGRAM_ID="${STABLECOIN_PROGRAM_ID:-}"

# Pays every transaction's fee. Defaults to the admin when unset.
FEE_PAYER="${FEE_PAYER:-}"

# --- collateral token (created only when COLLATERAL_HOLDING is set) ---
COLLATERAL_HOLDING="${COLLATERAL_HOLDING:-}"
COLLATERAL_NAME="${COLLATERAL_NAME:-COLLATERAL}"
COLLATERAL_SUPPLY="${COLLATERAL_SUPPLY:-1000000000000000000000}"
# Who may mint more collateral later. Defaults to the admin when unset.
COLLATERAL_MINT_AUTHORITY="${COLLATERAL_MINT_AUTHORITY:-}"

# The LEZ clock's account (`clock_core::clock_actor()`). Its program id changes between
# LEZ versions, so it is read from the chain.
CLOCK_ACCOUNT="${CLOCK_ACCOUNT:-4BdcjoXkq786TMWcBGGHqcxeLYMZmn17rL4eM9ZyRWNT}"

# Every rate, ratio and price below is 27-decimal fixed point (1.0 = 10^27),
# except the oracle price, which is Q64.64 (1.0 = 2^64).
FIXED_POINT_ONE="1000000000000000000000000000"
Q64_64_ONE="18446744073709551616"

# --- Initialize parameters (§8 bands are enforced on-chain) ---
# Defaults to the admin when unset.
STABLECOIN_FREEZE_AUTHORITY="${STABLECOIN_FREEZE_AUTHORITY:-}"
# ~5%/year: 1 + 1.5e-12 per millisecond.
STABLECOIN_STABILITY_FEE_PER_MS="${STABLECOIN_STABILITY_FEE_PER_MS:-1000000000001500000000000000}"
STABLECOIN_PROPORTIONAL_GAIN="${STABLECOIN_PROPORTIONAL_GAIN:-1000000000}"
STABLECOIN_INTEGRAL_GAIN="${STABLECOIN_INTEGRAL_GAIN:-0}"
# 150%.
STABLECOIN_MINIMUM_COLLATERALIZATION_RATIO="${STABLECOIN_MINIMUM_COLLATERALIZATION_RATIO:-1500000000000000000000000000}"
STABLECOIN_MINIMUM_MS_BETWEEN_RATE_UPDATES="${STABLECOIN_MINIMUM_MS_BETWEEN_RATE_UPDATES:-60000}"
# One day: the §8 maximum, since nothing refreshes the key-driven oracle on its own.
STABLECOIN_MAXIMUM_ORACLE_PRICE_AGE_MS="${STABLECOIN_MAXIMUM_ORACLE_PRICE_AGE_MS:-86400000}"
STABLECOIN_INITIAL_REDEMPTION_PRICE="${STABLECOIN_INITIAL_REDEMPTION_PRICE:-$FIXED_POINT_ONE}"
STABLECOIN_NAME="${STABLECOIN_NAME:-LEZ Stablecoin}"
# Required operator choices in raw atomic units, not RAY-scaled values.
STABLECOIN_MINIMUM_DEBT_AMOUNT="${STABLECOIN_MINIMUM_DEBT_AMOUNT:-}"
STABLECOIN_DEBT_CEILING="${STABLECOIN_DEBT_CEILING:-}"

# --- market price oracle ---
# Collateral per stablecoin, in Q64.64 (see PRICE SCALE above). Starts at parity
# with the initial redemption price.
STABLECOIN_ORACLE_INITIAL_PRICE="${STABLECOIN_ORACLE_INITIAL_PRICE:-$Q64_64_ONE}"
# At least the TWAP oracle's OBSERVATIONS_CAPACITY (2048); see THE WINDOW above.
STABLECOIN_ORACLE_WINDOW_DURATION="${STABLECOIN_ORACLE_WINDOW_DURATION:-16384000}"

# Everything a client, module or test needs to talk to this deployment.
STABLECOIN_MANIFEST_OUT="${STABLECOIN_MANIFEST_OUT:-target/stablecoin-deployment.json}"
MARKET_PRICE_ORACLE_ID="${MARKET_PRICE_ORACLE_ID:-}"
MARKET_PRICE_ORACLE=""; ENGINE=""
STABLECOIN_CHECKPOINT="${STABLECOIN_CHECKPOINT:-}"

###############################################################################
# Helpers
###############################################################################

BOLD=$'\033[1m'; DIM=$'\033[2m'; RED=$'\033[31m'; GRN=$'\033[32m'; YEL=$'\033[33m'; CYN=$'\033[36m'; RST=$'\033[0m'

# Diagnostics go to stderr, so a function can return a value on stdout.
hr()  { printf '%s\n' "${DIM}────────────────────────────────────────────────────────────────────────${RST}" >&2; }
log() { printf '%s\n' "$*" >&2; }
sec() { hr; printf '%s\n' "${BOLD}${CYN}==> $*${RST}" >&2; hr; }
kv()  { printf '  %-28s %s\n' "$1" "$2" >&2; }
die() { printf '%s\n' "${RED}✗ $*${RST}" >&2; exit 1; }
warn() { printf '%s\n' "${YEL}! $*${RST}" >&2; }

require_cmd()  { command -v "$1" >/dev/null 2>&1 || die "required command not found on PATH: $1"; }
require_file() { [ -f "$1" ] || die "required file not found: $1 (cwd=$(pwd))"; }
require_var()  { [ -n "${!1:-}" ] || die "$1 is required (a base58 account id or a wallet label) — see the header"; }

# Compare canonical nonnegative decimals without overflowing shell integers.
decimal_le() {
  [ "${#1}" -lt "${#2}" ] || {
    [ "${#1}" -eq "${#2}" ] && [[ "$1" == "$2" || "$1" < "$2" ]]
  }
}

validate_debt_limits() {
  local name value
  local maximum="340282366920938463463374607431768211455"
  for name in STABLECOIN_MINIMUM_DEBT_AMOUNT STABLECOIN_DEBT_CEILING; do
    value="${!name}"
    [ -n "$value" ] || die "$name is required (raw stablecoin atomic units, decimal u128)"
    [[ "$value" =~ ^[0-9]+$ ]] || die "$name must be an unsigned decimal u128"
    # Normalize leading zeros before comparing or recording the manifest.
    value="${value#"${value%%[!0]*}"}"
    value="${value:-0}"
    decimal_le "$value" "$maximum" || die "$name exceeds u128::MAX"
    [ "$value" != "0" ] || die "$name must be positive"
    printf -v "$name" '%s' "$value"
  done
  decimal_le "$STABLECOIN_MINIMUM_DEBT_AMOUNT" "$STABLECOIN_DEBT_CEILING" \
    || die "STABLECOIN_DEBT_CEILING must be at least STABLECOIN_MINIMUM_DEBT_AMOUNT"
}

# Run a transaction command, streaming its output, and die unless it changed state.
# spel exits 0 when a declared actor changed, 2 when simulation refused the call or
# the included transaction changed nothing; `wallet program-loader deploy` exits
# non-zero unless every segment and the header land.
#   tx "<description>" -- <cmd> [args...]
tx() {
  local desc="$1"; shift
  [ "$1" = "--" ] && shift
  sec "TX: $desc"
  log "${DIM}\$ $*${RST}"
  local rc=0
  "$@" >&2 || rc=$?
  [ "$rc" -eq 0 ] || die "$desc failed (exit $rc; see the output above and the sequencer log)"
  log "${GRN}✅ $desc${RST}"
}

# An actor's state as JSON, or nothing when the actor is empty.
#   state <idl> <program_id> <account>
state() {
  spel --idl "$1" --program "$2" inspect "$3@$2"
}

# The variant an actor's state holds (e.g. Definition, Engine, Price), or nothing.
#   variant <idl> <program_id> <account>
variant() {
  state "$1" "$2" "$3" | jq -r 'if . == null then empty else keys[0] end'
}

show() {
  sec "INSPECT: $3@$2"
  log "${DIM}\$ spel --idl $1 --program $2 inspect $3@$2${RST}"
  spel --idl "$1" --program "$2" inspect "$3@$2" >&2
}

# A fresh public wallet account's id.
new_account() {
  local out id
  local LEE_WALLET_HOME_DIR="${STABLECOIN_ACCOUNT_HOME:-${LEE_WALLET_HOME_DIR:-$HOME/.lee/wallet}}"
  export LEE_WALLET_HOME_DIR
  out="$(wallet account new public 2>&1)" \
    || { echo "$out" >&2; die "failed to create a wallet account"; }
  id="$(printf '%s' "$out" | sed -n 's|.*account_id Public/\([1-9A-HJ-NP-Za-km-z]*\).*|\1|p' | head -n1)"
  [ -n "$id" ] || { echo "$out" >&2; die "could not parse the new account id from the wallet output"; }
  printf '%s' "$id"
}

# Deploy a program through the program_loader to the selected header.
# The wallet chunks the user ELF inside the .bin
# into 96 KiB segments, so the file size only bounds the count; a dry run with that
# bound either passes or names the exact count, before uploading anything.
MAX_SEGMENT_DATA_LEN=98304
deploy_program() {
  local name="$1" bin="$2" header="$3" size n exact out i segs=()
  size="$(wc -c < "$bin" | tr -d ' ')"
  [ "$size" -gt 0 ] || die "program binary is empty: $bin"
  n=$(( (size + MAX_SEGMENT_DATA_LEN - 1) / MAX_SEGMENT_DATA_LEN ))
  local segment
  for i in $(seq 1 "$n"); do
    segment="$(new_account)"
    segs+=("Public/$segment")
  done
  out="$(wallet program-loader deploy --dry-run --elf "$bin" --header "Public/$header" \
           --segments "${segs[@]}" --immutable --payer "Public/$FEE_PAYER_ID" 2>&1 || true)"
  exact="$(printf '%s' "$out" | sed -n 's/.*splits into \([0-9][0-9]*\) segment.*/\1/p' | head -1)"
  [ -n "$exact" ] && segs=("${segs[@]:0:$exact}")
  log "${DIM}  $bin -> ${#segs[@]} segment(s), header $header${RST}"
  # Accounts are `Public/<id>`: a bare id is mistaken for a label.
  tx "deploy $name program" -- wallet program-loader deploy --elf "$bin" --header "Public/$header" \
    --segments "${segs[@]}" --immutable --payer "Public/$FEE_PAYER_ID"
}

# Resolve an input that is either a base58 account id or a wallet label.
resolve_account() {
  local value="$1" out
  if [[ "$value" =~ ^[1-9A-HJ-NP-Za-km-z]{32,44}$ ]]; then
    printf '%s' "$value"
    return 0
  fi
  out="$(wallet account id --account-id "$value" 2>/dev/null)" || return 1
  printf '%s' "$out" | grep -oE '[1-9A-HJ-NP-Za-km-z]{32,44}' | head -n1
}

# Pick the value for key $1 out of "key value" lines in $2.
field() { printf '%s' "$2" | awk -v k="$1" '$1==k {print $2; exit}'; }

###############################################################################
# 0. Preflight
###############################################################################
sec "Preflight"
validate_debt_limits
require_cmd wallet
require_cmd spel
require_cmd cargo
require_cmd jq
require_var STABLECOIN_ADMIN
if [ -n "$MARKET_PRICE_ORACLE_ID" ]; then
  for name in TOKEN_PROGRAM_ID TWAP_PROGRAM_ID STABLECOIN_PROGRAM_ID; do require_var "$name"; done
else
  require_var STABLECOIN_ORACLE_SOURCE
fi
require_var COLLATERAL_DEFINITION
[ -n "$COLLATERAL_HOLDING" ] || [ -n "$TOKEN_PROGRAM_ID" ] \
  || die "TOKEN_PROGRAM_ID is required for an existing collateral token (or set COLLATERAL_HOLDING to create one)"
[ -n "$STABLECOIN_PROGRAM_ID" ] || require_file "$STABLECOIN_BIN"
[ -n "$TWAP_PROGRAM_ID" ] || require_file "$TWAP_BIN"
[ -n "$TOKEN_PROGRAM_ID" ] || require_file "$TOKEN_BIN"
require_file "$STABLECOIN_IDL"; require_file "$TWAP_IDL"; require_file "$TOKEN_IDL"
kv "minimum debt (atomic units)" "$STABLECOIN_MINIMUM_DEBT_AMOUNT"
kv "debt ceiling (atomic units)" "$STABLECOIN_DEBT_CEILING"
kv "repo root"       "$REPO_ROOT"
kv "wallet home"     "${LEE_WALLET_HOME_DIR:-<wallet default>}"
[ -n "$STABLECOIN_PROGRAM_ID" ] || kv "stablecoin bin" "$STABLECOIN_BIN"
[ -n "$TWAP_PROGRAM_ID" ] || kv "twap_oracle bin" "$TWAP_BIN"
[ -n "$TOKEN_PROGRAM_ID" ] || kv "token bin" "$TOKEN_BIN"

###############################################################################
# 1. Resolve accounts
###############################################################################
sec "Resolve accounts"
ADMIN="$(resolve_account "$STABLECOIN_ADMIN")" || die "cannot resolve STABLECOIN_ADMIN=$STABLECOIN_ADMIN"
ORACLE_SOURCE=""
if [ -n "$MARKET_PRICE_ORACLE_ID" ]; then
  MARKET_PRICE_ORACLE="$(resolve_account "$MARKET_PRICE_ORACLE_ID")" || die "cannot resolve MARKET_PRICE_ORACLE_ID"
else
  ORACLE_SOURCE="$(resolve_account "$STABLECOIN_ORACLE_SOURCE")" \
    || die "cannot resolve STABLECOIN_ORACLE_SOURCE=$STABLECOIN_ORACLE_SOURCE"
fi
COLLATERAL_DEF="$(resolve_account "$COLLATERAL_DEFINITION")" \
  || die "cannot resolve COLLATERAL_DEFINITION=$COLLATERAL_DEFINITION"
FREEZE_AUTHORITY="$ADMIN"
if [ -n "$STABLECOIN_FREEZE_AUTHORITY" ]; then
  FREEZE_AUTHORITY="$(resolve_account "$STABLECOIN_FREEZE_AUTHORITY")" \
    || die "cannot resolve STABLECOIN_FREEZE_AUTHORITY=$STABLECOIN_FREEZE_AUTHORITY"
fi
COLLATERAL_HOLDING_ID=""; COLLATERAL_MINT_AUTHORITY_ID=""
if [ -n "$COLLATERAL_HOLDING" ]; then
  COLLATERAL_HOLDING_ID="$(resolve_account "$COLLATERAL_HOLDING")" \
    || die "cannot resolve COLLATERAL_HOLDING=$COLLATERAL_HOLDING"
  COLLATERAL_MINT_AUTHORITY_ID="$ADMIN"
  if [ -n "$COLLATERAL_MINT_AUTHORITY" ]; then
    COLLATERAL_MINT_AUTHORITY_ID="$(resolve_account "$COLLATERAL_MINT_AUTHORITY")" \
      || die "cannot resolve COLLATERAL_MINT_AUTHORITY=$COLLATERAL_MINT_AUTHORITY"
  fi
fi
FEE_PAYER_ID="$ADMIN"
if [ -n "$FEE_PAYER" ]; then
  FEE_PAYER_ID="$(resolve_account "$FEE_PAYER")" || die "cannot resolve FEE_PAYER=$FEE_PAYER"
fi
# Already-deployed programs; the rest are deployed in step 2.
TOKEN_PID=""; TWAP_PID=""; STABLECOIN_PID=""
for v in TOKEN TWAP STABLECOIN; do
  input="${v}_PROGRAM_ID"
  [ -n "${!input}" ] || continue
  pid="$(resolve_account "${!input}")" || die "cannot resolve $input=${!input}"
  printf -v "${v}_PID" '%s' "$pid"
done
for v in ADMIN COLLATERAL_DEF FREEZE_AUTHORITY FEE_PAYER_ID; do
  [ -n "${!v}" ] || die "failed to resolve account id for $v"
done
CLOCK_PROGRAM="$(spel inspect "$CLOCK_ACCOUNT" 2>/dev/null | jq -r 'keys[0] // empty' 2>/dev/null || true)"
[ -n "$CLOCK_PROGRAM" ] || die "no clock at CLOCK_ACCOUNT=$CLOCK_ACCOUNT (is the sequencer reachable?)"
CLOCK_ACTOR="$CLOCK_ACCOUNT@$CLOCK_PROGRAM"
kv "admin"                 "$ADMIN"
kv "fee payer"             "$FEE_PAYER_ID"
kv "freeze authority"      "$FREEZE_AUTHORITY"
kv "oracle source"         "$ORACLE_SOURCE"
kv "collateral definition" "$COLLATERAL_DEF"
if [ -n "$COLLATERAL_HOLDING_ID" ]; then
  kv "collateral holding"        "$COLLATERAL_HOLDING_ID"
  kv "collateral mint authority" "$COLLATERAL_MINT_AUTHORITY_ID"
fi
kv "clock"                 "$CLOCK_ACTOR"

derive_stablecoin() {
  sec "Stablecoin PDAs (stablecoin_pdas example)"
  log "${DIM}\$ cargo run -q -p stablecoin_program --example stablecoin_pdas -- $STABLECOIN_PID${RST}"
  PDAS="$(RISC0_DEV_MODE=1 RISC0_SKIP_BUILD=1 cargo run -q -p stablecoin_program --example stablecoin_pdas -- \
            "$STABLECOIN_PID")"
  printf '%s\n' "$PDAS" >&2
  ENGINE="$(field engine "$PDAS")"
  STABLECOIN_DEFINITION="$(field stablecoin_definition "$PDAS")"
  SURPLUS_HOLDING="$(field surplus_holding "$PDAS")"
  for v in ENGINE STABLECOIN_DEFINITION SURPLUS_HOLDING; do
    [ -n "${!v}" ] || die "failed to parse PDA $v from example output"
  done
}

derive_oracle() {
  # A Key source's current-tick actor lives on the source's own account.
  sec "Market price oracle (twap_oracle_pdas example)"
  log "${DIM}\$ cargo run -q -p twap_oracle_program --example twap_oracle_pdas -- $TWAP_PID $ORACLE_SOURCE key $STABLECOIN_ORACLE_WINDOW_DURATION${RST}"
  ORACLE_PDAS="$(RISC0_DEV_MODE=1 RISC0_SKIP_BUILD=1 cargo run -q -p twap_oracle_program --example twap_oracle_pdas -- \
                   "$TWAP_PID" "$ORACLE_SOURCE" key "$STABLECOIN_ORACLE_WINDOW_DURATION")"
  printf '%s\n' "$ORACLE_PDAS" >&2
  ORACLE_CURRENT_TICK="$(field current_tick_account "$ORACLE_PDAS")"
  ORACLE_OBSERVATIONS="$(field price_observations "$ORACLE_PDAS")"
  MARKET_PRICE_ORACLE="$(field oracle_price_account "$ORACLE_PDAS")"
  for v in ORACLE_CURRENT_TICK ORACLE_OBSERVATIONS \
           MARKET_PRICE_ORACLE; do
    [ -n "${!v}" ] || die "failed to parse PDA $v from example output"
  done
  [ "$ORACLE_CURRENT_TICK" = "$ORACLE_SOURCE" ] \
    || die "a Key source's current-tick actor should be its own account ($ORACLE_SOURCE), got $ORACLE_CURRENT_TICK"
}

# The standalone runner supplies a locked, channel-scoped checkpoint. Persist
# the intended header before uploading segments and confirm its ImageID after.
programs='{}'
checkpoint() {
  [ -n "$STABLECOIN_CHECKPOINT" ] || return 0
  jq -n --arg channelId "$STABLECOIN_CHANNEL" --argjson inputs "$STABLECOIN_INPUTS" \
    --argjson programs "$programs" '$ARGS.named' > "$STABLECOIN_CHECKPOINT.tmp"
  mv "$STABLECOIN_CHECKPOINT.tmp" "$STABLECOIN_CHECKPOINT"
}

record_program() {
  programs="$(jq --arg name "$1" --arg id "$2" --arg image "$3" --argjson pending "$4" \
    '.[$name] = {id: $id, image: $image, pending: $pending}' <<< "$programs")"
}

verify_program() {
  local name="$1" id="$2" expected="$3" image
  image="$(spel program-info "$id" --format json | jq -er --arg id "$id" 'select(.address == $id) | .image_id')" \
    || die "no $name program at $id"
  [[ "$image" =~ ^[0-9a-fA-F]{64}$ ]] || die "invalid $name ImageID"
  [ -z "$expected" ] || [ "$image" = "$expected" ] || die "$name ImageID differs from this deployment"
  record_program "$name" "$id" "$image" false
}

# Check every required signature and existing actor before the first transaction.
# An already initialized engine is read-only. An admin need not be in the deploying wallet.
signers=""
require_signer() {
  local role="$1" id="$2"
  if [ -z "$signers" ]; then
    signers="$(wallet account list | awk '{sub(/ \[.*/, ""); print $NF}')"
  fi
  grep -Fxq "Public/$id" <<< "$signers" || die "$role is not a public account in this wallet"
}

for name in TOKEN TWAP STABLECOIN; do
  pid="${name}_PID"; image="${name}_IMAGE_ID"; bin="${name}_BIN"; pending="${name}_PENDING_HEADER"
  if [ -n "${!pid}" ]; then
    verify_program "$name" "${!pid}" "${!image:-}"
  else
    require_signer FEE_PAYER "$FEE_PAYER_ID"
    actual="$(spel program-id "${!bin}" --format hex)"
    [[ "$actual" =~ ^[0-9a-fA-F]{64}$ ]] || die "invalid local $name ImageID"
    [ -z "${!image:-}" ] || [ "$actual" = "${!image}" ] || die "$name ImageID changed during deployment"
    printf -v "$image" '%s' "$actual"
    if [ -n "${!pending:-}" ]; then
      require_signer "$pending" "${!pending}"
      record_program "$name" "${!pending}" "$actual" true
    fi
  fi
done

engine_state=""
if [ -n "$STABLECOIN_PID" ]; then
  derive_stablecoin
  engine_state="$(variant "$STABLECOIN_IDL" "$STABLECOIN_PID" "$ENGINE")"
  if [ -z "$engine_state" ]; then
    [ "$STABLECOIN_PID" != "$COLLATERAL_DEF" ] && [ "$STABLECOIN_PID" != "$COLLATERAL_HOLDING_ID" ] \
      || die "the stablecoin header must not double as a collateral token account"
    if [ -n "$TOKEN_PID" ]; then
      header_state="$(variant "$TOKEN_IDL" "$TOKEN_PID" "$STABLECOIN_PID")"
      [ -z "$header_state" ] || die "the stablecoin header's initial holding must be empty"
    fi
    require_signer STABLECOIN_PROGRAM_ID "$STABLECOIN_PID"
    require_signer FEE_PAYER "$FEE_PAYER_ID"
  else
    [ "$engine_state" = Engine ] || die "unexpected state at engine"
    [ -n "$TOKEN_PID" ] && [ -n "$TWAP_PID" ] || die "existing engine requires TOKEN_PROGRAM_ID and TWAP_PROGRAM_ID"
  fi
fi

collateral_state=""
if [ -n "$TOKEN_PID" ]; then
  collateral_state="$(variant "$TOKEN_IDL" "$TOKEN_PID" "$COLLATERAL_DEF")"
fi
if [ -z "$collateral_state" ]; then
  [ -z "$engine_state" ] && [ -n "$COLLATERAL_HOLDING_ID" ] || die "no token definition at COLLATERAL_DEFINITION=$COLLATERAL_DEF"
  [ "$COLLATERAL_DEF" != "$COLLATERAL_HOLDING_ID" ] || die "collateral definition and holding must differ"
  [ "$COLLATERAL_MINT_AUTHORITY_ID" != 11111111111111111111111111111111 ] || die "zero collateral mint authority"
  if [ -n "$TOKEN_PID" ]; then
    holding_state="$(variant "$TOKEN_IDL" "$TOKEN_PID" "$COLLATERAL_HOLDING_ID")"
    [ -z "$holding_state" ] || die "collateral holding must be empty"
  fi
  require_signer COLLATERAL_DEFINITION "$COLLATERAL_DEF"
  require_signer COLLATERAL_HOLDING "$COLLATERAL_HOLDING_ID"
  require_signer FEE_PAYER "$FEE_PAYER_ID"
elif [ "$collateral_state" != Definition ]; then
  die "expected a fungible token definition at COLLATERAL_DEFINITION"
elif [ -n "$COLLATERAL_HOLDING_ID" ]; then
  state "$TOKEN_IDL" "$TOKEN_PID" "$COLLATERAL_HOLDING_ID" | jq -e --arg def "$COLLATERAL_DEF" \
    '.Holding.definition_id == $def' >/dev/null || die "collateral holding belongs to another token"
  state "$TOKEN_IDL" "$TOKEN_PID" "$COLLATERAL_DEF" | jq -e --arg auth "$COLLATERAL_MINT_AUTHORITY_ID" \
    '.Definition.authority == $auth' >/dev/null || die "collateral mint authority does not match"
fi

verify_oracle() {
  state "$TWAP_IDL" "$TWAP_PID" "$MARKET_PRICE_ORACLE" | jq -e \
    --arg coin "$STABLECOIN_DEFINITION" --arg collateral "$COLLATERAL_DEF" --arg source "$ORACLE_SOURCE" \
    '.Price | ($source == "" or .source_id == $source) and
              ((.base_asset == $coin and .quote_asset == $collateral) or
               (.quote_asset == $coin and .base_asset == $collateral)) and
               (.price | type == "string" and test("^[1-9][0-9]*$"))' >/dev/null \
    || die "the oracle must quote the stablecoin/collateral pair with a positive price"
}

tick_state=""; price_state=""; ORACLE_OBSERVATIONS=""
if [ -n "$TWAP_PID" ]; then
  if [ -n "$ORACLE_SOURCE" ]; then
    derive_oracle
    tick_state="$(variant "$TWAP_IDL" "$TWAP_PID" "$ORACLE_SOURCE")"
    [ -z "$tick_state" ] || [ "$tick_state" = CurrentTick ] || die "invalid oracle source"
  fi
  price_state="$(variant "$TWAP_IDL" "$TWAP_PID" "$MARKET_PRICE_ORACLE")"
fi
if [ -n "$price_state" ]; then
  [ -z "$ORACLE_SOURCE" ] || [ -n "$tick_state" ] || die "missing current tick for existing oracle"
  [ -n "$STABLECOIN_PID" ] || die "existing oracle requires STABLECOIN_PROGRAM_ID"
  verify_oracle
elif [ -n "$MARKET_PRICE_ORACLE_ID" ] || [ -n "$engine_state" ]; then
  die "no price at the requested oracle account"
else
  require_signer STABLECOIN_ORACLE_SOURCE "$ORACLE_SOURCE"
  require_signer FEE_PAYER "$FEE_PAYER_ID"
fi

###############################################################################
# 2. Deploy programs
###############################################################################
for name in TOKEN TWAP STABLECOIN; do
  pid="${name}_PID"; image="${name}_IMAGE_ID"; bin="${name}_BIN"; pending="${name}_PENDING_HEADER"
  [ -z "${!pid}" ] || continue
  header="${!pending:-}"
  [ -n "$header" ] || header="$(new_account)"
  record_program "$name" "$header" "${!image}" true
  checkpoint
  deploy_program "$name" "${!bin}" "$header"
  verify_program "$name" "$header" "${!image}"
  printf -v "$pid" '%s' "$header"
  checkpoint
done
if [ -z "$ENGINE" ]; then derive_stablecoin; fi
if [ -z "$MARKET_PRICE_ORACLE" ]; then derive_oracle; fi
if [ -z "$engine_state" ]; then checkpoint; fi

sec "Program ids (deployed header accounts)"
kv "stablecoin program id"  "$STABLECOIN_PID"
kv "twap_oracle program id" "$TWAP_PID"
kv "token program id"       "$TOKEN_PID"

###############################################################################
# 3. Collateral token: create it, or confirm the existing one
###############################################################################
# The definition's token actor is the root; the definition and the holding both sign,
# since the call initializes both.
if [ "$collateral_state" = Definition ]; then
  sec "Collateral token (existing)"
  kv "found" "$COLLATERAL_DEF"
else
  tx "create collateral token: $COLLATERAL_NAME" -- \
    spel --idl "$TOKEN_IDL" --program "$TOKEN_PID" --fee-payer "$FEE_PAYER_ID" send \
      --root "$COLLATERAL_DEF" --signer "$COLLATERAL_DEF" --signer "$COLLATERAL_HOLDING_ID" \
      -- new-definition --name "$COLLATERAL_NAME" --total-supply "$COLLATERAL_SUPPLY" \
      --mint-authority "$COLLATERAL_MINT_AUTHORITY_ID" --holding "$COLLATERAL_HOLDING_ID"
fi
show "$TOKEN_IDL" "$TOKEN_PID" "$COLLATERAL_DEF"

###############################################################################
# 4. Create the market price oracle before initialization, so the controller can
#    use it immediately. Initialization also permits a missing oracle.
###############################################################################
if [ -n "$MARKET_PRICE_ORACLE_ID" ]; then
  sec "External market price oracle"
elif [ -n "$tick_state" ]; then
  sec "Oracle current-tick actor (existing)"
  kv "found" "$ORACLE_SOURCE@$TWAP_PID"
else
  tx "create the oracle's current-tick actor" -- \
    spel --idl "$TWAP_IDL" --program "$TWAP_PID" --fee-payer "$FEE_PAYER_ID" send \
      --root "$ORACLE_SOURCE" --signer "$ORACLE_SOURCE" --no-auto-actors \
      -- create-current-tick-account --initial-price "$STABLECOIN_ORACLE_INITIAL_PRICE"
fi

if [ -n "$price_state" ]; then
  sec "Oracle price account (existing)"
  kv "found" "$MARKET_PRICE_ORACLE@$TWAP_PID"
else
  tx "open the oracle window (stablecoin quoted in collateral)" -- \
    spel --idl "$TWAP_IDL" --program "$TWAP_PID" --fee-payer "$FEE_PAYER_ID" send \
      --root "$ORACLE_SOURCE" --signer "$ORACLE_SOURCE" --no-auto-actors \
      --actor "$CLOCK_ACTOR" --actor "$ORACLE_OBSERVATIONS@$TWAP_PID" \
      --actor "$MARKET_PRICE_ORACLE@$TWAP_PID" \
      -- create-price-accounts --window-duration "$STABLECOIN_ORACLE_WINDOW_DURATION" \
      --base-asset "$STABLECOIN_DEFINITION" --quote-asset "$COLLATERAL_DEF"
fi
show "$TWAP_IDL" "$TWAP_PID" "$MARKET_PRICE_ORACLE"
verify_oracle

###############################################################################
# 5. Initialize the stablecoin program
###############################################################################
# The root is the program account, signed by the header's key; the signature marks both
# program@stablecoin and program@token, the definition's empty initial holding (§10.1).
if [ "$engine_state" = Engine ]; then
  sec "Stablecoin engine (existing, already initialized)"
  kv "found" "$ENGINE@$STABLECOIN_PID"
else
  tx "initialize the stablecoin program" -- \
    spel --idl "$STABLECOIN_IDL" --program "$STABLECOIN_PID" --fee-payer "$FEE_PAYER_ID" send \
      --root "$STABLECOIN_PID" --signer "$STABLECOIN_PID" --no-auto-actors \
      --actor "$STABLECOIN_DEFINITION@$TOKEN_PID" --actor "$STABLECOIN_PID@$TOKEN_PID" \
      --actor "$SURPLUS_HOLDING@$TOKEN_PID" --actor "$ENGINE@$STABLECOIN_PID" \
      --actor "$CLOCK_ACTOR" \
      -- initialize \
      --initial-admin-account-id "$ADMIN" \
      --freeze-authority-account-id "$FREEZE_AUTHORITY" \
      --token-program-id "$TOKEN_PID" \
      --collateral-definition-id "$COLLATERAL_DEF" \
      --market-price-oracle-id "$MARKET_PRICE_ORACLE" \
      --market-price-oracle-program-id "$TWAP_PID" \
      --initial-stability-fee-per-millisecond "$STABLECOIN_STABILITY_FEE_PER_MS" \
      --initial-controller-proportional-gain "$STABLECOIN_PROPORTIONAL_GAIN" \
      --initial-controller-integral-gain "$STABLECOIN_INTEGRAL_GAIN" \
      --initial-minimum-collateralization-ratio "$STABLECOIN_MINIMUM_COLLATERALIZATION_RATIO" \
      --minimum-milliseconds-between-rate-updates "$STABLECOIN_MINIMUM_MS_BETWEEN_RATE_UPDATES" \
      --maximum-oracle-price-age-milliseconds "$STABLECOIN_MAXIMUM_ORACLE_PRICE_AGE_MS" \
      --initial-redemption-price "$STABLECOIN_INITIAL_REDEMPTION_PRICE" \
      --stablecoin-name "$STABLECOIN_NAME" \
      --minimum-debt-amount "$STABLECOIN_MINIMUM_DEBT_AMOUNT" \
      --debt-ceiling "$STABLECOIN_DEBT_CEILING"
fi

###############################################################################
# 6. Verify
###############################################################################
show "$STABLECOIN_IDL" "$STABLECOIN_PID" "$ENGINE"
show "$TOKEN_IDL" "$TOKEN_PID" "$STABLECOIN_DEFINITION"
show "$TOKEN_IDL" "$TOKEN_PID" "$SURPLUS_HOLDING"
ENGINE_VIEW="$(state "$STABLECOIN_IDL" "$STABLECOIN_PID" "$ENGINE" \
                 | jq -r '.Engine.parameters | "\(.stablecoin_definition_id) \(.collateral_definition_id) \(.market_price_oracle_id) \(.market_price_oracle_program_id) \(.token_program_id)"' \
                   2>/dev/null || true)"
[ "$ENGINE_VIEW" = "$STABLECOIN_DEFINITION $COLLATERAL_DEF $MARKET_PRICE_ORACLE $TWAP_PID $TOKEN_PID" ] \
  || die "the engine's parameters ($ENGINE_VIEW) don't match this deployment"
# The manifest records what the engine enforces. With an existing engine, `Initialize` was
# skipped and these inputs were never applied; the admin may also have changed them since.
read -r ENGINE_ADMIN ENGINE_FREEZE_AUTHORITY ENGINE_MINIMUM_DEBT_AMOUNT ENGINE_DEBT_CEILING \
  <<< "$(state "$STABLECOIN_IDL" "$STABLECOIN_PID" "$ENGINE" \
           | jq -r '.Engine.parameters
                    | [.admin_account_id, .freeze_authority_account_id, .minimum_debt_amount, .debt_ceiling]
                    | if all(. != null) then join(" ") else empty end' \
             2>/dev/null || true)"
[ -n "${ENGINE_DEBT_CEILING:-}" ] || die "cannot read the engine's parameters at $ENGINE@$STABLECOIN_PID"
for pair in "admin:ADMIN:ENGINE_ADMIN" "freeze authority:FREEZE_AUTHORITY:ENGINE_FREEZE_AUTHORITY" \
            "minimum debt:STABLECOIN_MINIMUM_DEBT_AMOUNT:ENGINE_MINIMUM_DEBT_AMOUNT" \
            "debt ceiling:STABLECOIN_DEBT_CEILING:ENGINE_DEBT_CEILING"; do
  IFS=: read -r label requested enforced <<< "$pair"
  [ "${!requested}" = "${!enforced}" ] \
    || warn "the engine's $label is ${!enforced}, not $requested=${!requested}; the manifest records the engine's"
done
state "$TOKEN_IDL" "$TOKEN_PID" "$STABLECOIN_DEFINITION" | jq -e --arg def "$STABLECOIN_DEFINITION" \
  '.Definition.authority == $def' >/dev/null || die "invalid stablecoin definition at $STABLECOIN_DEFINITION"
state "$TOKEN_IDL" "$TOKEN_PID" "$SURPLUS_HOLDING" | jq -e --arg def "$STABLECOIN_DEFINITION" \
  '.Holding.definition_id == $def' >/dev/null || die "invalid surplus holding at $SURPLUS_HOLDING"
checkpoint

###############################################################################
# 7. Write the deployment manifest
###############################################################################
ORACLE_WINDOW="$STABLECOIN_ORACLE_WINDOW_DURATION"
[ -n "$ORACLE_SOURCE" ] || ORACLE_WINDOW=null
sec "Write deployment manifest -> $STABLECOIN_MANIFEST_OUT"
mkdir -p "$(dirname "$STABLECOIN_MANIFEST_OUT")"
jq -n \
  --arg minimumDebtAmount "$ENGINE_MINIMUM_DEBT_AMOUNT" \
  --arg debtCeiling "$ENGINE_DEBT_CEILING" \
  --arg stablecoinBin "$STABLECOIN_BIN" \
  --arg stablecoinIdl "$STABLECOIN_IDL" \
  --arg stablecoinProgramId "$STABLECOIN_PID" \
  --arg twapOracleBin "$TWAP_BIN" \
  --arg twapOracleIdl "$TWAP_IDL" \
  --arg twapOracleProgramId "$TWAP_PID" \
  --arg tokenIdl "$TOKEN_IDL" \
  --arg tokenProgramId "$TOKEN_PID" \
  --arg admin "$ENGINE_ADMIN" \
  --arg freezeAuthority "$ENGINE_FREEZE_AUTHORITY" \
  --arg engine "$ENGINE" \
  --arg stablecoinDefinition "$STABLECOIN_DEFINITION" \
  --arg surplusHolding "$SURPLUS_HOLDING" \
  --arg collateralDefinition "$COLLATERAL_DEF" \
  --arg collateralHolding "$COLLATERAL_HOLDING_ID" \
  --arg collateralMintAuthority "$COLLATERAL_MINT_AUTHORITY_ID" \
  --arg marketPriceOracle "$MARKET_PRICE_ORACLE" \
  --arg marketPriceOracleObservations "$ORACLE_OBSERVATIONS" \
  --arg marketPriceOracleSource "$ORACLE_SOURCE" \
  --argjson marketPriceOracleWindowDuration "$ORACLE_WINDOW" \
  --arg clock "$CLOCK_ACTOR" \
  '{schemaVersion: 3} + $ARGS.named | .marketPriceOracleProgramId = .twapOracleProgramId' \
  > "$STABLECOIN_MANIFEST_OUT"
kv "wrote" "$STABLECOIN_MANIFEST_OUT"

sec "Done — deployment summary"
log "${GRN}✅ Stablecoin deployed and initialized.${RST}"
log ""
log "${BOLD}Programs${RST}"
kv "stablecoin"                 "$STABLECOIN_PID"
kv "twap_oracle"                "$TWAP_PID"
kv "token"                      "$TOKEN_PID"
log ""
log "${BOLD}Stablecoin accounts${RST}"
kv "engine"                     "$ENGINE"
kv "stablecoin definition"      "$STABLECOIN_DEFINITION"
kv "surplus holding"            "$SURPLUS_HOLDING"
log ""
log "${BOLD}Roles${RST}"
kv "admin"                      "$ENGINE_ADMIN"
kv "freeze authority"           "$ENGINE_FREEZE_AUTHORITY"
log ""
log "${BOLD}Collateral token${RST}"
kv "definition"                 "$COLLATERAL_DEF"
if [ -n "$COLLATERAL_HOLDING_ID" ]; then
  kv "holding"                  "$COLLATERAL_HOLDING_ID"
  kv "mint authority"           "$COLLATERAL_MINT_AUTHORITY_ID"
fi
log ""
log "${BOLD}Market price oracle${RST}"
kv "price account"              "$MARKET_PRICE_ORACLE"
kv "price source (key)"         "$ORACLE_SOURCE"
kv "window (ms)"                "$STABLECOIN_ORACLE_WINDOW_DURATION"
kv "initial price"              "$STABLECOIN_ORACLE_INITIAL_PRICE (2^64 = 1.0)"
kv "stale after (ms)"           "$STABLECOIN_MAXIMUM_ORACLE_PRICE_AGE_MS"
kv "clock"                      "$CLOCK_ACTOR"
log ""
kv "all of the above, as JSON"  "$STABLECOIN_MANIFEST_OUT"
log ""
log "${YEL}The oracle price only moves when its source sends UpdateCurrentTick and someone then"
log "sends RecordTick and PublishPrice to $ORACLE_SOURCE@$TWAP_PID; the controller skips it"
log "once it is older than ${STABLECOIN_MAXIMUM_ORACLE_PRICE_AGE_MS} ms.${RST}"
