#!/usr/bin/env bash
# Token flows with private accounts through `spel` and the wallet only: private initialization,
# public -> private credits (recovery binding), private -> private credits (sealed),
# private -> public transfers, private burns, a credit that waits for its recipient's holding,
# and credits to a private account in a second wallet, known to the sender only by its keys.
# Every step is checked with `spel inspect`, which reads private accounts from the wallet's
# decrypted copies.
#
# Runs in RISC Zero dev mode: the wallet runs every guest and the sequencer checks every result
# against the chain, but receipts are fake. The sequencer must run in dev mode too, or it
# refuses them. Real proving takes tens of minutes per private call on a laptop.
#
# e2e/run.sh starts a local sequencer and runs every suite against it. To run this one against
# a sequencer of your own (locally, `make run-sequencer-standalone` in the LEZ checkout, started
# with RISC0_DEV_MODE=1), with `spel`, the LEZ `wallet` and jq on PATH, at the versions
# e2e/README.md names:
#
#   RISC0_DEV_MODE=1 FEE_PAYER=<funded public account> LEE_WALLET_HOME_DIR=<wallet> \
#     e2e/suites/token-private.sh
#
# TOKEN_PROGRAM reuses a deployed program instead of deploying target/guest/token.bin
# (`make build-programs`; GUEST_DIR moves it). The IDL comes from artifacts/.
# e2e/lib/common.sh has PRIVATE_FEE_BUDGET and STEP_TIMEOUT.
#
# Programs: token
set -euo pipefail

source "$(dirname "${BASH_SOURCE[0]}")/../lib/common.sh"
e2e_init --private

echo "# Programs"
token_program="$(program_address token)"
echo "  token $token_program"
use_program token "$token_program"

run_id="e2etp$(date +%s)"
for name in usdc alice; do
  wallet account new public --label "$run_id-$name" >/dev/null
done
# bob, carol and dave: private token holders.
for name in bob carol dave; do
  wallet account new private --label "$run_id-$name" >/dev/null
done
usdc="$run_id-usdc" alice="$run_id-alice"
bob="$run_id-bob" carol="$run_id-carol" dave="$run_id-dave"
echo "  public  $run_id-{usdc,alice}"
echo "  private $run_id-{bob,carol,dave}"

echo "# Private fee budgets"
fund_private "$bob" "$carol" "$dave"

native_program=11111111111111111111111111111111
T=(--program token send)

echo "# Token: setup (public)"
send "create USDC, 1000 to alice" 0 "${T[@]}" --root "$usdc" --signer "$usdc" \
  --signer "$alice" -- new-definition --name USDC --total-supply 1000 --mint-authority none \
  --holding "$alice"
expect "alice holds 1000" "$alice@token" .Holding.balance 1000

echo "# Token: private holdings"
for holder in "$bob" "$carol"; do
  send_private "initialize $holder's private holding through the public definition" 0 \
    "${T[@]}" --root "$holder" --signer "$holder" --actor "$usdc" -- \
    initialize-holding --definition "$usdc"
  expect "$holder holds 0" "$holder@token" .Holding.balance 0
done

echo "# Token: public -> private (recovery binding)"
send_private "transfer 300 alice -> bob, published with bob's recovery binding" 0 "${T[@]}" \
  --root "$alice" --signer "$alice" --recover "$bob" -- transfer --to "$bob" --amount 300
expect "alice holds 700" "$alice@token" .Holding.balance 700
expect "bob still holds 0 until he receives" "$bob@token" .Holding.balance 0
receive "bob receives the transfer" 0 "$bob" "$token_program"
expect "bob holds 300" "$bob@token" .Holding.balance 300

echo "# Token: private -> private (sealed)"
send_private "transfer 100 bob -> carol, sealed to carol" 0 "${T[@]}" --root "$bob" \
  --signer "$bob" --seal "$carol" -- transfer --to "$carol" --amount 100
expect "bob holds 200" "$bob@token" .Holding.balance 200
receive "carol receives the transfer" 0 "$carol" "$token_program"
expect "carol holds 100" "$carol@token" .Holding.balance 100

echo "# Token: private -> public"
send_private "transfer 40 carol -> alice, applied in the transaction" 0 "${T[@]}" \
  --root "$carol" --signer "$carol" --actor "$alice@token" -- transfer --to "$alice" --amount 40
expect "carol holds 60" "$carol@token" .Holding.balance 60
expect "alice holds 740" "$alice@token" .Holding.balance 740

echo "# Token: private burn"
send_private "burn 50 from bob, the public definition declared" 0 "${T[@]}" --root "$bob" \
  --signer "$bob" --actor "$usdc" -- burn --amount 50
expect "bob holds 150" "$bob@token" .Holding.balance 150
expect "supply is 950" "$usdc@token" .Definition.total_supply 950

echo "# Token: refusals"
# SPEL v0.8.1 reports a typed guest exit during private simulation as a build error (status 1).
send_private "REFUSED: private transfer without bob's --signer" 1 "${T[@]}" --root "$bob" \
  --seal "$carol" -- transfer --to "$carol" --amount 1
because "Program exited with non-zero code 1 after "
send_private "REFUSED: private transfer over the balance" 1 "${T[@]}" --root "$bob" \
  --signer "$bob" --seal "$carol" -- transfer --to "$carol" --amount 5000
because "Program exited with non-zero code 2 after "
expect "bob still holds 150" "$bob@token" .Holding.balance 150

echo "# Token: a credit waits for its recipient's holding"
send_private "transfer 10 bob -> dave, who holds no USDC yet" 0 "${T[@]}" --root "$bob" \
  --signer "$bob" --seal "$dave" -- transfer --to "$dave" --amount 10
expect "bob holds 140" "$bob@token" .Holding.balance 140
receive "REFUSED: dave receives before he has a holding" 1 "$dave" "$token_program"
send_private "initialize dave's private holding" 0 "${T[@]}" --root "$dave" --signer "$dave" \
  --actor "$usdc" -- initialize-holding --definition "$usdc"
receive "dave receives the waiting transfer" 0 "$dave" "$token_program"
expect "dave holds 10" "$dave@token" .Holding.balance 10

echo "# A recipient in another wallet"
# gina's account lives in a second wallet. This one knows only her keys, so each credit reaches
# her only through her own wallet scanning the chain with her viewing key.
recipient_home="$work/recipient-wallet"
mkdir -p "$recipient_home"
cp "$LEE_WALLET_HOME_DIR/wallet_config.json" "$recipient_home/"
# An empty password leaves the second wallet unencrypted, so nothing prompts.
as_recipient() { LEE_WALLET_HOME_DIR="$recipient_home" LEE_WALLET_PASSWORD='' "$@"; }
gina="$run_id-gina"
as_recipient wallet account new private --label "$gina" >/dev/null
as_recipient wallet account show-keys --account-id "$gina" >"$work/gina.keys"
gina_keys="keys:$work/gina.keys"
echo "  private $gina (second wallet)"

# bob funds her privately, sealed: a public sender would publish her address's one recovery
# binding, and alice's --recover below is meant to.
run "fund gina from bob by her keys, sealed" 0 wallet auth-transfer send --from "$bob" \
  --to-keys "$work/gina.keys" --amount "$((fee_budget / 10))"
# Funding sent to keys is published, not applied: gina's wallet receives it like any credit.
run "gina's wallet syncs" 0 as_recipient wallet account sync-private --yes
as_recipient receive "gina receives her fee budget in her wallet" 0 "$gina" "$native_program"
as_recipient expect "gina has native balance for her fees" "$gina@native" \
  '(.balance | tonumber) > 0' true

# gina's wallet doesn't know this wallet's labels: name the definition by id.
usdc_id="$(id_of "$usdc")"
as_recipient send_private "gina initializes her private holding from her wallet" 0 "${T[@]}" \
  --root "$gina" --signer "$gina" --actor "$usdc_id" -- initialize-holding --definition "$usdc_id"
as_recipient expect "gina holds 0" "$gina@token" .Holding.balance 0

# No private account of this wallet is in the call, so name one to pay; otherwise the wallet
# charges alice, the public signer.
send_private "transfer 30 alice -> gina by her keys, with her recovery binding" 0 \
  --fee-payer "$bob" "${T[@]}" --root "$alice" --signer "$alice" --recover "$gina_keys" -- \
  transfer --to "$gina_keys" --amount 30
expect "alice holds 710" "$alice@token" .Holding.balance 710
run "gina's wallet syncs" 0 as_recipient wallet account sync-private --yes
as_recipient receive "gina receives alice's transfer in her wallet" 0 "$gina" "$token_program"
as_recipient expect "gina holds 30" "$gina@token" .Holding.balance 30

send_private "transfer 20 bob -> gina, sealed to her keys" 0 "${T[@]}" --root "$bob" \
  --signer "$bob" --seal "$gina_keys" -- transfer --to "$gina_keys" --amount 20
expect "bob holds 120" "$bob@token" .Holding.balance 120
run "gina's wallet syncs" 0 as_recipient wallet account sync-private --yes
as_recipient receive "gina receives bob's sealed transfer in her wallet" 0 "$gina" "$token_program"
as_recipient expect "gina holds 50" "$gina@token" .Holding.balance 50

# gina's address is bound now, and the wallet reuses the binding: with nothing else private,
# the credit goes in a public transaction, which a public account pays for.
send_private "REFUSED: a private fee payer for a credit to a bound address" 1 \
  --fee-payer "$bob" "${T[@]}" --root "$alice" --signer "$alice" --recover "$gina_keys" -- \
  transfer --to "$gina_keys" --amount 5
send "transfer 5 alice -> gina, her binding already on chain: a public transaction" 0 \
  "${T[@]}" --root "$alice" --signer "$alice" --recover "$gina_keys" -- \
  transfer --to "$gina_keys" --amount 5
expect "alice holds 705" "$alice@token" .Holding.balance 705
run "gina's wallet syncs" 0 as_recipient wallet account sync-private --yes
as_recipient receive "gina receives the public transfer in her wallet" 0 "$gina" "$token_program"
as_recipient expect "gina holds 55" "$gina@token" .Holding.balance 55

e2e_finish
