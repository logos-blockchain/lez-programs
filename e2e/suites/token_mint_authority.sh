#!/usr/bin/env bash
# Faucet (token_mint_authority) flows through `spel` and the wallet only: deploy the token and
# faucet programs, create a definition the faucet mints, claim into existing and fresh holdings,
# and the refusals: the cooldown, a fresh holding without its owner's signature, a claim without
# the claimant's signature, a definition the faucet can't mint, and the faucet named as the
# token program. Every step is checked on chain with `spel inspect`.
#
# e2e/run.sh starts a local sequencer and runs every suite against it. To run this one against
# a sequencer of your own (locally, `make run-sequencer-standalone` in the LEZ checkout), with
# `spel`, the LEZ `wallet` and jq on PATH, at the versions
# e2e/README.md names:
#
#   FEE_PAYER=<funded public account> LEE_WALLET_HOME_DIR=<wallet> \
#     e2e/suites/token_mint_authority.sh
#
# Needs cargo too: the faucet's PDAs come from the crate's examples.
# TOKEN_PROGRAM / TOKEN_MINT_AUTHORITY_PROGRAM reuse deployed programs instead of deploying
# target/guest/<program>.bin (`make build-programs`; GUEST_DIR moves it). The IDLs come from
# artifacts/.
#
# Programs: token token_mint_authority
set -euo pipefail

source "$(dirname "${BASH_SOURCE[0]}")/../lib/common.sh"
e2e_init cargo

echo "# Programs"
token_program="$(program_address token)"
faucet_program="$(program_address token_mint_authority)"
echo "  token  $token_program"
echo "  faucet $faucet_program"
use_program token "$token_program"
use_program token_mint_authority "$faucet_program"

faucet_pdas
authority="$(pda mint_authority "$faucet_program" "$token_program")"
echo "  mint authority $authority"
clock_actor="$(find_clock_actor)"
echo "  clock $clock_actor"

run_id="e2ef$(date +%s)"
names="usdc eurc gold alice frank jack bob carol erin dave hank ivan"
for name in $names; do
  wallet account new public --label "$run_id-$name" >/dev/null
done
usdc="$run_id-usdc" eurc="$run_id-eurc" gold="$run_id-gold"
alice="$run_id-alice" frank="$run_id-frank" jack="$run_id-jack"
bob="$run_id-bob" carol="$run_id-carol" erin="$run_id-erin" dave="$run_id-dave" hank="$run_id-hank"
ivan="$run_id-ivan"
echo "  accounts $run_id-{${names// /,}}"

T=(--program token send)
F=(--program token_mint_authority send)
# FAUCET_MINT_AMOUNT is 10,000 tokens of 18 decimals; bash arithmetic stops at 2^63.
grant=10000000000000000000000 grants2=20000000000000000000000 grants4=40000000000000000000000

# claim <description> <expected exit> <claimant> <definition> <holding> [spel send args...]: a
# public claim by <claimant> into <holding>, declaring every actor it reaches. The claimant
# signs unless the extra args say otherwise (--no-claimant-signer).
claim() {
  local description="$1" expected="$2" claimant="$3" definition="$4" holding="$5"
  shift 5
  local claimant_id definition_id holding_id allowance signer=(--signer "$claimant") extra=()
  for arg in "$@"; do
    if [ "$arg" = --no-claimant-signer ]; then signer=(); else extra+=("$arg"); fi
  done
  claimant_id="$(id_of "$claimant")" definition_id="$(id_of "$definition")"
  holding_id="$(id_of "$holding")"
  allowance="$(pda faucet_allowance "$faucet_program" "$token_program" "$claimant_id" \
    "$definition_id")"
  # The destination's faucet actor is the root itself when the claimant claims for itself.
  local destination=(--actor "$holding_id")
  [ "$holding_id" = "$claimant_id" ] && destination=()
  send "$description" "$expected" "${F[@]}" --root "$claimant" ${signer[@]+"${signer[@]}"} ${extra[@]+"${extra[@]}"} \
    --no-auto-actors --actor "$allowance" --actor "$clock_actor" ${destination[@]+"${destination[@]}"} \
    --actor "$holding_id@$token_program" --actor "$authority@$token_program" \
    --actor "$definition_id@$token_program" -- faucet-mint --token-program-id \
    "${TOKEN_ID_OVERRIDE:-$token_program}" --definition "$definition_id" --to "$holding_id"
}

# expect_allowance <description> <claimant> <definition>: the claimant's allowance for the
# definition records a claim.
expect_allowance() {
  local allowance
  allowance="$(pda faucet_allowance "$faucet_program" "$token_program" "$(id_of "$2")" \
    "$(id_of "$3")")"
  expect "$1" "$allowance@token_mint_authority" '(.Allowance.last_mint_ms | tonumber) > 0' true
}

echo "# Setup"
send "create USDC, supply 0, minted by the faucet" 0 "${T[@]}" --root "$usdc" --signer "$usdc" \
  --signer "$alice" -- new-definition --name USDC --total-supply 0 --mint-authority "$authority" \
  --holding "$alice"
send "create EURC, supply 0, minted by the faucet" 0 "${T[@]}" --root "$eurc" --signer "$eurc" \
  --signer "$frank" -- new-definition --name EURC --total-supply 0 --mint-authority "$authority" \
  --holding "$frank"
send "create GOLD, minted by bob, not the faucet" 0 "${T[@]}" --root "$gold" --signer "$gold" \
  --signer "$jack" -- new-definition --name GOLD --total-supply 0 --mint-authority "$bob" \
  --holding "$jack"
expect "alice holds 0 USDC" "$alice@token" .Holding.balance 0

echo "# Claims into an existing holding"
claim "bob claims USDC into alice's holding" 0 "$bob" "$usdc" "$alice"
expect "alice holds one grant" "$alice@token" .Holding.balance "$grant"
expect "USDC supply is one grant" "$usdc@token" .Definition.total_supply "$grant"
expect_allowance "bob's USDC allowance records the claim" "$bob" "$usdc"
claim "REFUSED: bob claims USDC again within the cooldown" 2 "$bob" "$usdc" "$alice"
because "Program exited with non-zero code 1 after "
expect "alice still holds one grant" "$alice@token" .Holding.balance "$grant"
claim "carol claims USDC into alice's holding: her own allowance" 0 "$carol" "$usdc" "$alice"
expect "alice holds two grants" "$alice@token" .Holding.balance "$grants2"
claim "bob claims EURC: an allowance per definition" 0 "$bob" "$eurc" "$frank"
expect "frank holds one EURC grant" "$frank@token" .Holding.balance "$grant"

echo "# Claims into a fresh holding"
claim "REFUSED: erin claims into dave's fresh holding without dave's signature" 2 "$erin" \
  "$usdc" "$dave"
because "Program exited with non-zero code 1 after "
expect "dave holds nothing" "$dave" 'has("token")' false
claim "erin claims into dave's fresh holding, dave signing" 0 "$erin" "$usdc" "$dave" \
  --signer "$dave"
expect "dave holds one grant" "$dave@token" .Holding.balance "$grant"
claim "hank claims into his own fresh holding with one signature" 0 "$hank" "$usdc" "$hank"
expect "hank holds one grant" "$hank@token" .Holding.balance "$grant"

echo "# Refusals"
claim "REFUSED: alice spends ivan's allowance, signing only as the holder" 2 "$ivan" "$usdc" \
  "$alice" --no-claimant-signer --signer "$alice"
because "Program exited with non-zero code 1 after "
claim "REFUSED: carol claims GOLD, which the faucet can't mint" 2 "$carol" "$gold" "$jack"
because "Program exited with non-zero code 1 after "
expect "jack still holds 0 GOLD" "$jack@token" .Holding.balance 0
TOKEN_ID_OVERRIDE="$faucet_program" claim "REFUSED: the faucet named as the token program" 2 \
  "$ivan" "$usdc" "$alice"
because "Program exited with non-zero code 1 after "
expect "USDC supply is four grants" "$usdc@token" .Definition.total_supply "$grants4"

e2e_finish
