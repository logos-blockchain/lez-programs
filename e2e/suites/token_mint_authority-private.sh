#!/usr/bin/env bash
# Faucet (token_mint_authority) claims by private claimants through `spel` and the wallet only:
# a private claimant claims into a public holding, its allowance is public and keyed by its
# account, the cooldown holds on its next claim, and a claim without its signature is refused.
# Every step is checked with `spel inspect`.
#
# A credit into a private holding needs the faucet's mint promoted to the private side, which
# spel doesn't offer: the integration tests cover it (tests/token_mint_authority/privacy.rs).
#
# Runs in RISC Zero dev mode, like token-private.sh.
#
# e2e/run.sh starts a local sequencer and runs every suite against it. To run this one against
# a sequencer of your own (locally, `make run-sequencer-standalone` in the LEZ checkout, started
# with RISC0_DEV_MODE=1), with `spel`, the LEZ `wallet` and jq on PATH, at the versions
# e2e/README.md names:
#
#   RISC0_DEV_MODE=1 FEE_PAYER=<funded public account> LEE_WALLET_HOME_DIR=<wallet> \
#     e2e/suites/token_mint_authority-private.sh
#
# Needs cargo too: the faucet's PDAs come from the crate's examples.
# TOKEN_PROGRAM / TOKEN_MINT_AUTHORITY_PROGRAM reuse deployed programs instead of deploying
# target/guest/<program>.bin (`make build-programs`; GUEST_DIR moves it). The IDLs come from
# artifacts/. e2e/lib/common.sh has PRIVATE_FEE_BUDGET and STEP_TIMEOUT.
#
# Programs: token token_mint_authority
set -euo pipefail

source "$(dirname "${BASH_SOURCE[0]}")/../lib/common.sh"
e2e_init --private cargo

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

run_id="e2efp$(date +%s)"
for name in usdc alice; do
  wallet account new public --label "$run_id-$name" >/dev/null
done
for name in bob carol; do
  wallet account new private --label "$run_id-$name" >/dev/null
done
usdc="$run_id-usdc" alice="$run_id-alice" bob="$run_id-bob" carol="$run_id-carol"
echo "  public  $run_id-{usdc,alice}"
echo "  private $run_id-{bob,carol}"

echo "# Private fee budgets"
fund_private "$bob" "$carol"

T=(--program token send)
F=(--program token_mint_authority send)
# FAUCET_MINT_AMOUNT is 10,000 tokens of 18 decimals; bash arithmetic stops at 2^63.
grant=10000000000000000000000 grants2=20000000000000000000000

# claim <description> <expected exit> <claimant> <holding> [spel send args...]: a claim of USDC
# by the private <claimant> into the public <holding>. spel picks the private fee payer (a
# private --signer).
claim() {
  local description="$1" expected="$2" claimant="$3" holding="$4"
  shift 4
  local claimant_id definition_id holding_id allowance
  claimant_id="$(id_of "$claimant")" definition_id="$(id_of "$usdc")"
  holding_id="$(id_of "$holding")"
  allowance="$(pda faucet_allowance "$faucet_program" "$token_program" "$claimant_id" \
    "$definition_id")"
  run "$description" "$expected" spel_ "${F[@]}" --root "$claimant" "$@" --no-auto-actors \
    --actor "$allowance" --actor "$clock_actor" --actor "$holding_id" \
    --actor "$holding_id@$token_program" --actor "$authority@$token_program" \
    --actor "$definition_id@$token_program" -- faucet-mint --token-program-id \
    "$token_program" --definition "$definition_id" --to "$holding_id"
}

# expect_allowance <description> <claimant>: the claimant's public allowance for USDC records a
# claim.
expect_allowance() {
  local allowance
  allowance="$(pda faucet_allowance "$faucet_program" "$token_program" "$(id_of "$2")" \
    "$(id_of "$usdc")")"
  expect "$1" "$allowance@token_mint_authority" '(.Allowance.last_mint_ms | tonumber) > 0' true
}

echo "# Setup (public)"
send "create USDC, supply 0, minted by the faucet" 0 "${T[@]}" --root "$usdc" --signer "$usdc" \
  --signer "$alice" -- new-definition --name USDC --total-supply 0 --mint-authority "$authority" \
  --holding "$alice"
expect "alice holds 0 USDC" "$alice@token" .Holding.balance 0

echo "# A private claimant"
# SPEL v0.8.1 reports a typed guest exit during private simulation as a build error (status 1).
claim "REFUSED: bob claims without his --signer" 1 "$bob" "$alice"
because "Program exited with non-zero code 1 after "
expect "alice still holds 0" "$alice@token" .Holding.balance 0
claim "bob claims privately into alice's public holding" 0 "$bob" "$alice" --signer "$bob"
expect "alice holds one grant" "$alice@token" .Holding.balance "$grant"
expect "USDC supply is one grant" "$usdc@token" .Definition.total_supply "$grant"
expect_allowance "bob's public allowance records the claim" "$bob"
claim "REFUSED: bob claims again within the cooldown" 1 "$bob" "$alice" --signer "$bob"
because "Program exited with non-zero code 1 after "
expect "alice still holds one grant" "$alice@token" .Holding.balance "$grant"
claim "carol claims privately: her own allowance" 0 "$carol" "$alice" --signer "$carol"
expect "alice holds two grants" "$alice@token" .Holding.balance "$grants2"
expect_allowance "carol's public allowance records the claim" "$carol"

e2e_finish
