#!/usr/bin/env bash
# NFT flows through `spel` and the wallet only: deploy, create, initialize, print, transfer,
# burn; refusals; one account holding state under two programs; the CLI guardrails between the
# token and NFT IDLs. Every step is checked on chain with `spel inspect`.
#
# e2e/run.sh starts a local sequencer and runs every suite against it. To run this one against
# a sequencer of your own (locally, `make run-sequencer-standalone` in the LEZ checkout), with
# `spel`, the LEZ `wallet` and jq on PATH, at the versions
# e2e/README.md names:
#
#   FEE_PAYER=<funded public account> LEE_WALLET_HOME_DIR=<wallet> e2e/suites/nft.sh
#
# TOKEN_PROGRAM / NFT_PROGRAM reuse deployed programs instead of deploying
# target/guest/<program>.bin (`make build-programs`; GUEST_DIR moves it). The IDLs come from
# artifacts/.
#
# Programs: token nft
set -euo pipefail

source "$(dirname "${BASH_SOURCE[0]}")/../lib/common.sh"
e2e_init

echo "# Programs"
token_program="$(program_address token)"
nft_program="$(program_address nft)"
echo "  token $token_program"
echo "  nft   $nft_program"
use_program token "$token_program"
use_program nft "$nft_program"

run_id="e2en$(date +%s)"
for name in usdc alice bob art dave; do
  wallet account new public --label "$run_id-$name" >/dev/null
done
usdc="$run_id-usdc" alice="$run_id-alice" bob="$run_id-bob" art="$run_id-art" dave="$run_id-dave"
echo "  accounts $run_id-{usdc,alice,bob,art,dave}"

T=(--program token send)
N=(--program nft send)

echo "# NFT"
send "create Art, 3 printable, master alice" 0 "${N[@]}" --root "$art" --signer "$art" \
  --signer "$alice" -- new-definition --name Art --printable-supply 3 \
  --metadata '{"standard":"Simple","uri":"ipfs://e2e","creators":"e2e"}' --master "$alice"
expect "definition keeps the metadata" "$art@nft" .Definition.metadata.uri ipfs://e2e
expect "alice holds the master with 3 print rights" "$alice@nft" .Master.print_balance 3
send "initialize dave's holding" 0 "${N[@]}" --root "$dave" --signer "$dave" -- \
  initialize-holding --definition "$art"
send "initialize bob's holding" 0 "${N[@]}" --root "$bob" --signer "$bob" -- \
  initialize-holding --definition "$art"
send "print alice -> dave" 0 "${N[@]}" --root "$alice" --signer "$alice" -- print-nft --to "$dave"
expect "the master has 2 print rights left" "$alice@nft" .Master.print_balance 2
expect "dave owns a copy" "$dave@nft" .Copy.owned true
send "transfer the copy dave -> bob" 0 "${N[@]}" --root "$dave" --signer "$dave" -- \
  transfer --to "$bob"
expect "dave's holding is empty" "$dave@nft" .Copy.owned false
expect "bob owns the copy" "$bob@nft" .Copy.owned true
send "burn bob's copy" 0 "${N[@]}" --root "$bob" --signer "$bob" --actor "$art" -- burn --amount 1
expect "printable supply is 2" "$art@nft" .Definition.printable_supply 2
send "REFUSED: print without the master's signature" 2 "${N[@]}" --root "$alice" -- \
  print-nft --to "$dave"
expect "the master still has 2 print rights" "$alice@nft" .Master.print_balance 2

echo "# One account, two programs"
send "create USDC, 1000 to alice" 0 "${T[@]}" --root "$usdc" --signer "$usdc" \
  --signer "$alice" -- new-definition --name USDC --total-supply 1000 --mint-authority none \
  --holding "$alice"
expect "alice's token holding is beside her NFT master" "$alice@token" .Holding.balance 1000
expect "alice's NFT master is untouched by the token flow" "$alice@nft" .Master.print_balance 2
# Her account also holds LEZ's signature program state (her next signing key), as any signer's
# does, so check only for the two programs.
states="$(spel_ inspect "$alice" 2>/dev/null | jq -r 'keys | join(",")')"
if [[ ",$states," == *",nft,"* && ",$states," == *",token,"* ]]; then
  pass "alice holds state under nft and token"
else
  echo "states: $states" >"$log"; fail "alice holds state under nft and token"
fi

echo "# Guardrails"
refused "a token IDL doesn't decode an NFT actor" --idl "$repo_root/artifacts/token-idl.json" \
  inspect "$alice@nft"
because "the 'token' IDL doesn't describe the 'nft' program"
refused "a token message isn't sent to an NFT actor" --program token send --root "$alice@nft" \
  --signer "$alice" --dry-run -- transfer --to "$bob" --amount 1
because "the root is on the 'nft' program but the IDL is 'token'"

e2e_finish
