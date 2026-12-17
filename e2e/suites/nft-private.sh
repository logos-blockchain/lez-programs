#!/usr/bin/env bash
# NFT flows with private accounts through `spel` and the wallet only: private holdings, a public
# master printing to a private holding (recovery binding), private -> private transfers
# (sealed), private burns, a copy that waits while its recipient holds one, and a copy sealed to
# a private account in a second wallet, known to the sender only by its keys. Every step is
# checked with `spel inspect`, which reads private accounts from the wallet's decrypted copies.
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
#     e2e/suites/nft-private.sh
#
# NFT_PROGRAM reuses a deployed program instead of deploying target/guest/nft.bin
# (`make build-programs`; GUEST_DIR moves it). The IDL comes from artifacts/.
# e2e/lib/common.sh has PRIVATE_FEE_BUDGET and STEP_TIMEOUT.
#
# Programs: nft
set -euo pipefail

source "$(dirname "${BASH_SOURCE[0]}")/../lib/common.sh"
e2e_init --private

echo "# Programs"
nft_program="$(program_address nft)"
echo "  nft $nft_program"
use_program nft "$nft_program"

run_id="e2enp$(date +%s)"
for name in alice art; do
  wallet account new public --label "$run_id-$name" >/dev/null
done
# emma and frank: private NFT holders.
for name in emma frank; do
  wallet account new private --label "$run_id-$name" >/dev/null
done
alice="$run_id-alice" art="$run_id-art" emma="$run_id-emma" frank="$run_id-frank"
echo "  public  $run_id-{alice,art}"
echo "  private $run_id-{emma,frank}"

echo "# Private fee budgets"
fund_private "$emma" "$frank"

native_program=11111111111111111111111111111111
N=(--program nft send)

echo "# NFT: setup (public)"
send "create Art, 3 printable, master alice" 0 "${N[@]}" --root "$art" --signer "$art" \
  --signer "$alice" -- new-definition --name Art --printable-supply 3 \
  --metadata '{"standard":"Simple","uri":"ipfs://e2e-private","creators":"e2e"}' \
  --master "$alice"
expect "alice holds the master with 3 print rights" "$alice@nft" .Master.print_balance 3

echo "# NFT: private holdings"
for holder in "$emma" "$frank"; do
  send_private "initialize $holder's private NFT holding" 0 "${N[@]}" --root "$holder" \
    --signer "$holder" --actor "$art" -- initialize-holding --definition "$art"
  expect "$holder's holding is empty" "$holder@nft" .Copy.owned false
done

echo "# NFT: public master prints to a private holding"
send_private "print alice -> emma, published with emma's recovery binding" 0 "${N[@]}" \
  --root "$alice" --signer "$alice" --recover "$emma" -- print-nft --to "$emma"
expect "the master has 2 print rights left" "$alice@nft" .Master.print_balance 2
receive "emma receives the copy" 0 "$emma" "$nft_program"
expect "emma owns a copy" "$emma@nft" .Copy.owned true

echo "# NFT: private -> private"
send_private "transfer emma's copy -> frank, sealed to frank" 0 "${N[@]}" --root "$emma" \
  --signer "$emma" --seal "$frank" -- transfer --to "$frank"
expect "emma's holding is empty" "$emma@nft" .Copy.owned false
receive "frank receives the copy" 0 "$frank" "$nft_program"
expect "frank owns the copy" "$frank@nft" .Copy.owned true

echo "# NFT: a copy waits while its recipient holds one"
send_private "print alice -> frank, who already owns a copy" 0 "${N[@]}" --root "$alice" \
  --signer "$alice" --recover "$frank" -- print-nft --to "$frank"
expect "the master has 1 print right left" "$alice@nft" .Master.print_balance 1
receive "REFUSED: frank receives while he owns a copy" 1 "$frank" "$nft_program"
send_private "burn frank's copy, the public definition declared" 0 "${N[@]}" --root "$frank" \
  --signer "$frank" --actor "$art" -- burn --amount 1
expect "printable supply is 2" "$art@nft" .Definition.printable_supply 2
receive "frank receives the waiting copy" 0 "$frank" "$nft_program"
expect "frank owns a copy again" "$frank@nft" .Copy.owned true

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

# frank funds her privately, sealed, so her address's recovery binding isn't published.
run "fund gina from frank by her keys, sealed" 0 wallet auth-transfer send --from "$frank" \
  --to-keys "$work/gina.keys" --amount "$((fee_budget / 10))"
# Funding sent to keys is published, not applied: gina's wallet receives it like any credit.
run "gina's wallet syncs" 0 as_recipient wallet account sync-private --yes
as_recipient receive "gina receives her fee budget in her wallet" 0 "$gina" "$native_program"
as_recipient expect "gina has native balance for her fees" "$gina@native" \
  '(.balance | tonumber) > 0' true

# gina's wallet doesn't know this wallet's labels: name the definition by id.
art_id="$(id_of "$art")"
as_recipient send_private "gina initializes her private NFT holding from her wallet" 0 "${N[@]}" \
  --root "$gina" --signer "$gina" --actor "$art_id" -- initialize-holding --definition "$art_id"
send_private "transfer frank's copy -> gina, sealed to her keys" 0 "${N[@]}" --root "$frank" \
  --signer "$frank" --seal "$gina_keys" -- transfer --to "$gina_keys"
expect "frank's holding is empty" "$frank@nft" .Copy.owned false
run "gina's wallet syncs" 0 as_recipient wallet account sync-private --yes
as_recipient receive "gina receives frank's copy in her wallet" 0 "$gina" "$nft_program"
as_recipient expect "gina owns the copy" "$gina@nft" .Copy.owned true

e2e_finish
