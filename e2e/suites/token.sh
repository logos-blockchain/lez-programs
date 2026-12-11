#!/usr/bin/env bash
# Token flows through `spel` and the wallet only: deploy, create, initialize, transfer, mint,
# burn; refusals; the CLI guardrails. Every step is checked on chain with `spel inspect`.
#
# e2e/run.sh starts a local sequencer and runs every suite against it. To run this one against
# a sequencer of your own (locally, `make run-sequencer-standalone` in the LEZ checkout), with
# `spel`, the LEZ `wallet`, jq and openssl on PATH, at the versions
# e2e/README.md names:
#
#   FEE_PAYER=<funded public account> LEE_WALLET_HOME_DIR=<wallet> e2e/suites/token.sh
#
# TOKEN_PROGRAM reuses a deployed program instead of deploying target/guest/token.bin
# (`make build-programs`; GUEST_DIR moves it). The IDL comes from artifacts/.
#
# Programs: token
set -euo pipefail

source "$(dirname "${BASH_SOURCE[0]}")/../lib/common.sh"
e2e_init openssl

echo "# Programs"
token_program="$(program_address token)"
echo "  token $token_program"
use_program token "$token_program"

run_id="e2et$(date +%s)"
for name in usdc alice bob; do
  wallet account new public --label "$run_id-$name" >/dev/null
done
usdc="$run_id-usdc" alice="$run_id-alice" bob="$run_id-bob"
echo "  accounts $run_id-{usdc,alice,bob}"

T=(--program token send)

echo "# Token"
send "create USDC, 1000 to alice, mintable by its definition" 0 "${T[@]}" --root "$usdc" \
  --signer "$usdc" --signer "$alice" -- new-definition --name USDC --total-supply 1000 \
  --mint-authority "$usdc" --holding "$alice"
expect "definition holds supply 1000" "$usdc@token" .Definition.total_supply 1000
expect "alice holds 1000" "$alice@token" .Holding.balance 1000
send "initialize bob's holding" 0 "${T[@]}" --root "$bob" --signer "$bob" -- \
  initialize-holding --definition "$usdc"
expect "bob holds 0" "$bob@token" .Holding.balance 0
send "transfer 300 alice -> bob" 0 "${T[@]}" --root "$alice" --signer "$alice" -- \
  transfer --to "$bob" --amount 300
send "mint 50 to bob" 0 "${T[@]}" --root "$usdc" --signer "$usdc" -- \
  mint --definition "$usdc" --to "$bob" --amount 50
send "burn 20 from bob, definition declared with --actor" 0 "${T[@]}" --root "$bob" \
  --signer "$bob" --actor "$usdc" -- burn --amount 20
expect "alice holds 700" "$alice@token" .Holding.balance 700
expect "bob holds 330" "$bob@token" .Holding.balance 330
expect "supply is 1030" "$usdc@token" .Definition.total_supply 1030

send "REFUSED: transfer more than the balance" 2 "${T[@]}" --root "$alice" --signer "$alice" -- \
  transfer --to "$bob" --amount 5000
send "REFUSED: burn without declaring the definition" 2 "${T[@]}" --root "$bob" \
  --signer "$bob" -- burn --amount 1
send "REFUSED: transfer without the sender's signature" 2 "${T[@]}" --root "$alice" -- \
  transfer --to "$bob" --amount 1
expect "alice still holds 700" "$alice@token" .Holding.balance 700
expect "bob still holds 330" "$bob@token" .Holding.balance 330

echo "# Guardrails"
actors="$(spel_ --program token send --root "$bob" --signer "$bob" --actor "$usdc" \
  --dry-run=json -- burn --amount 1 2>"$log" | jq -c '[.actors[] | .reason]')"
if [ "$actors" = '["root","--actor"]' ]; then pass "dry run lists root and --actor"; else
  echo "actors: $actors" >>"$log"; fail "dry run lists root and --actor"; fi
stranger="0x$(openssl rand -hex 32)"
refused "a signer whose key the wallet lacks is rejected" --program token send --root "$alice" \
  --signer "$stranger" --dry-run -- transfer --to "$bob" --amount 1
because "this wallet doesn't hold its signing key"
refused "an unknown message field is rejected" --program token send --root "$alice" \
  --signer "$alice" --dry-run -- transfer --to "$bob" --amont 1
because "--amont: unknown argument for 'transfer'"

e2e_finish
