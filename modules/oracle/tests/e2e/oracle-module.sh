#!/usr/bin/env bash
# oracle_module through a headless logoscore daemon: a key source creates its feed, opens a
# window and moves its price; anyone records and publishes, the source paying for one record; and
# the refusals the module answers before sending. Every step is checked on chain through the module's own feedState.
#
# e2e/run.sh starts a local sequencer and runs every suite against it. To run this one against
# a sequencer of your own, with `spel`, the LEZ `wallet`, jq and nix on PATH:
#
#   FEE_PAYER=<funded public account> LEE_WALLET_HOME_DIR=<wallet> \
#     modules/oracle/tests/e2e/oracle-module.sh
#
# TWAP_ORACLE_PROGRAM reuses a deployed program instead of deploying target/guest/twap_oracle.bin.
# The module then checks no binary against it unless TWAP_ORACLE_PROGRAM_BIN names the one
# deployed there, behind an immutable header. e2e/lib/logoscore.sh lists the rest.
#
# Programs: twap_oracle
set -euo pipefail

e2e_lib="$(dirname "${BASH_SOURCE[0]}")/../../../../e2e/lib"
source "$e2e_lib/common.sh"
source "$e2e_lib/logoscore.sh"
e2e_init nix
logoscore_init oracle_module

# 1.0 in Q64.64, and 2.0.
ONE=18446744073709551616
TWO=36893488147419103232
# A sampling interval of 20 s (window / 2048), longer than a block: a publish refuses a tail of
# more than four intervals past the newest observation.
WINDOW=40960000
INTERVAL_SECS=20

echo "# Program"
oracle_program="$(program_address twap_oracle)"
oracle_bin="$(program_binary twap_oracle)"
echo "  twap_oracle $oracle_program${oracle_bin:+ ($oracle_bin)}"

echo "# Accounts"
SOURCE="$(new_account)"   # the key source
BASE="$(new_account)"     # the priced asset: stored data, never derived from
QUOTE="$(new_account)"
for name in SOURCE BASE QUOTE; do
  printf '  %-8s %s\n' "$name" "${!name}"
done
# The source pays for one of its own records, as a fee payer only.
run "fund SOURCE for fees" 0 wallet auth-transfer send \
  --from "$wallet_fee_payer" --to "Public/$SOURCE" --amount "$fee_budget"

# The module checks the binary against the deployed program, when the binary is known to be it.
binary=()
[ -n "$oracle_bin" ] && binary=("TWAP_ORACLE_PROGRAM_BIN=$oracle_bin")
logoscore_start "TWAP_ORACLE_PROGRAM_ID=$oracle_program" ${binary[@]+"${binary[@]}"}

# request <jq object filter> [jq args...]: a request map as logosctl passes one.
request() {
  local filter="$1"
  shift
  echo "json:$(jq -cn --arg source "$SOURCE" --arg window "$WINDOW" --arg payer "$payer" \
    "$@" "$filter")"
}
feed() { module_call feedState "$(request '{priceSourceId: $source, windowDurationMs: $window}')"; }
tick() { feed | jq -r '.result.currentTick.tick // "-"'; }
entries() { feed | jq -r '.result.observations.totalEntries // "-"'; }
price() { feed | jq -r '.result.price.price // "-"'; }
price_above_one() { feed | jq -r --arg one "$ONE" '(.result.price.price // "0" | tonumber) > ($one | tonumber)'; }
keeper='{priceSourceId: $source, windowDurationMs: $window, feePayerId: $payer}'

echo "# Program info"
# With a binary, an ImageID shows the module checked it against the deployed header.
out="$(module_call programInfo)" || true
if [ "$(jq -r .result.status <<<"$out")" = ok ] \
  && { [ -z "$oracle_bin" ] || [ -n "$(jq -r '.result.imageIdHex // empty' <<<"$out")" ]; }; then
  pass "programInfo"
else
  echo "$out" >"$log"
  fail "programInfo"
fi
eventually "no feed yet" - tick

echo "# Create the feed"
module_send createCurrentTickAccount \
  "$(request '{priceSourceId: $source, initialPrice: $price, feePayerId: $payer}' --arg price "$ONE")"
eventually "tick at 1.0" 0 tick
module_refused account_not_initialized recordTick "$(request "$keeper")"
module_send createPriceAccounts "$(request '{priceSourceId: $source, windowDurationMs: $window,
  baseAssetId: $base, quoteAssetId: $quote, feePayerId: $payer}' --arg base "$BASE" --arg quote "$QUOTE")"
eventually "first observation" 1 entries
eventually "opening price" "$ONE" price

echo "# The price doubles; anyone records and publishes"
module_send updateCurrentTick \
  "$(request '{priceSourceId: $source, price: $price, feePayerId: $payer}' --arg price "$TWO")"
eventually "tick at 2.0" 6931 tick
# A record lands once a sampling interval has passed since the last observation.
sleep $((INTERVAL_SECS + 5))
module_send recordTick "$(request "$keeper")"
eventually "second observation" 2 entries
module_send publishPrice "$(request "$keeper")"
eventually "published price above 1.0" true price_above_one

echo "# The source pays for its own record"
# Its current tick is the record's root, which doesn't sign: it co-signs for the fee alone.
sleep $((INTERVAL_SECS + 5))
module_send recordTick "$(request '{priceSourceId: $source, windowDurationMs: $window,
  feePayerId: $source}')"
eventually "third observation" 3 entries

echo "# Refused before sending"
module_refused already_initialized createCurrentTickAccount \
  "$(request '{priceSourceId: $source, initialPrice: "1", feePayerId: $payer}')"
module_refused already_initialized createPriceAccounts "$(request '{priceSourceId: $source,
  windowDurationMs: $window, baseAssetId: $source, quoteAssetId: $source, feePayerId: $payer}')"
# An account whose key the wallet doesn't hold.
module_refused source_not_signable createCurrentTickAccount \
  "$(request '{priceSourceId: $other, initialPrice: "1", feePayerId: $payer}' --arg other "$(printf '11%.0s' {1..32})")"
# A program source opens its feed from its program, not from a wallet.
module_refused bad_request createCurrentTickAccount "$(request '{priceSourceId: $source,
  priceSourceProgramId: $source, initialPrice: "1", feePayerId: $payer}')"
module_refused account_not_initialized publishPrice \
  "$(request '{priceSourceId: $source, windowDurationMs: "4096000", feePayerId: $payer}')"
module_refused invalid_window recordTick \
  "$(request '{priceSourceId: $source, windowDurationMs: "2047", feePayerId: $payer}')"
module_refused invalid_numeric_value updateCurrentTick \
  "$(request '{priceSourceId: $source, price: "1.5", feePayerId: $payer}')"
module_refused invalid_fee_payer recordTick \
  "$(request '{priceSourceId: $source, windowDurationMs: $window, feePayerId: ""}')"

e2e_finish
