#!/usr/bin/env bash
# nft_module through a headless logoscore daemon: create, initialize, print, transfer, burn,
# the wallet listing, and the refusals the module answers before sending or the wallet's
# simulation returns. Every step is checked on chain through the module's own inspect calls.
#
# e2e/run.sh starts a local sequencer and runs every suite against it. To run this one against
# a sequencer of your own, with `spel`, the LEZ `wallet`, jq and nix on PATH:
#
#   FEE_PAYER=<funded public account> LEE_WALLET_HOME_DIR=<wallet> \
#     modules/nft/tests/e2e/nft-module.sh
#
# NFT_PROGRAM reuses a deployed program instead of deploying target/guest/nft.bin. The module
# then checks no binary against it unless NFT_PROGRAM_BIN names the one deployed there, behind an
# immutable header. e2e/lib/logoscore.sh lists the rest.
#
# Programs: nft
set -euo pipefail

e2e_lib="$(dirname "${BASH_SOURCE[0]}")/../../../../e2e/lib"
source "$e2e_lib/common.sh"
source "$e2e_lib/logoscore.sh"
e2e_init nix
logoscore_init nft_module

echo "# Program"
nft_program="$(program_address nft)"
nft_bin="$(program_binary nft)"
echo "  nft $nft_program${nft_bin:+ ($nft_bin)}"

echo "# Accounts"
ART="$(new_account)"          # the definition
ALICE="$(new_account)"        # the master
BOB="$(new_account)"
CAROL="$(new_account)"
DAVE="$(new_account)"
OTHER="$(new_account)"        # a second NFT's definition
OTHER_MASTER="$(new_account)"
ERIN="$(new_account)"         # stays fresh
HANK="$(new_account)"         # stays fresh
for name in ART ALICE BOB CAROL DAVE OTHER OTHER_MASTER ERIN HANK; do
  printf '  %-12s %s\n' "$name" "${!name}"
done

# The module checks the binary against the deployed program, when the binary is known to be it.
binary=()
[ -n "$nft_bin" ] && binary=("NFT_PROGRAM_BIN=$nft_bin")
logoscore_start "NFT_PROGRAM_ID=$nft_program" ${binary[@]+"${binary[@]}"}

supply() { module_call inspectDefinition "$1" | jq -r '.result.definition.printableSupplyRaw // "-"'; }
uri() { module_call inspectDefinition "$1" | jq -r '.result.definition.metadata.uri // "-"'; }
kind() { module_call inspectHolding "$1" | jq -r '.result.holding.kind // "-"'; }
print_balance() { module_call inspectHolding "$1" | jq -r '.result.holding.printBalanceRaw // "-"'; }
# Not `// "-"`: jq's alternative operator replaces false too.
owned() { module_call inspectHolding "$1" | jq -r '.result.holding.owned | if . == null then "-" else tostring end'; }

echo "# Program info"
# With a binary, an ImageID shows the module checked it against the deployed header.
out="$(module_call programInfo)" || true
if [ "$(jq -r .result.status <<<"$out")" = ok ] \
  && { [ -z "$nft_bin" ] || [ -n "$(jq -r '.result.imageIdHex // empty' <<<"$out")" ]; }; then
  pass "programInfo"
else
  echo "$out" >"$log"
  fail "programInfo"
fi

echo "# Create"
module_send createNft "$ART" "$ALICE" Art 3 Simple ipfs://art me "$payer"
eventually "supply" 3 supply "$ART"
eventually "uri" ipfs://art uri "$ART"
eventually "alice" master kind "$ALICE"
eventually "alice print balance" 3 print_balance "$ALICE"

echo "# Initialize and print"
module_send initializeHolding "$ART" "$BOB" "$payer"
eventually "bob" copy kind "$BOB"
eventually "bob owned" false owned "$BOB"
module_send printNft "$ALICE" "$BOB" "$payer"
eventually "bob owned" true owned "$BOB"
eventually "alice print balance" 2 print_balance "$ALICE"

echo "# Transfer a copy, then the master"
module_send initializeHolding "$ART" "$CAROL" "$payer"
eventually "carol" copy kind "$CAROL"
module_send transfer "$BOB" "$CAROL" "$payer"
eventually "carol owned" true owned "$CAROL"
eventually "bob owned" false owned "$BOB"
module_send initializeHolding "$ART" "$DAVE" "$payer"
eventually "dave" copy kind "$DAVE"
module_send transfer "$ALICE" "$DAVE" "$payer"
eventually "dave" master kind "$DAVE"
eventually "dave print balance" 2 print_balance "$DAVE"
eventually "alice print balance" 0 print_balance "$ALICE"

echo "# Print from the new master, burn"
module_send printNft "$DAVE" "$BOB" "$payer"
eventually "bob owned" true owned "$BOB"
eventually "dave print balance" 1 print_balance "$DAVE"
module_send burn "$ART" "$CAROL" 1 "$payer"
eventually "carol owned" false owned "$CAROL"
eventually "supply" 2 supply "$ART"

echo "# Wallet listing"
# listed <id> <accountType> <kind>: the last listing has that row. A master's row also names its
# definition, so matching an id anywhere in the reply proves nothing.
listed() {
  jq -e --arg id "$1" --arg type "$2" --arg kind "$3" \
    '.result.status == "ok"
     and any(.result.accounts[]; .accountId == $id and .accountType == $type and .kind == $kind)' \
    <<<"$out" >/dev/null
}
out="$(module_call walletNftAccounts)" || true
if listed "$ART" definition nft && listed "$DAVE" holding master && listed "$CAROL" holding copy; then
  pass "walletNftAccounts lists the definition, the master and a copy"
else
  echo "$out" >"$log"
  fail "walletNftAccounts lists the definition, the master and a copy"
fi

echo "# A second NFT"
module_send createNft "$OTHER" "$OTHER_MASTER" Other 2 Expanded "" "" "$payer"
eventually "other supply" 2 supply "$OTHER"

echo "# Refused before sending"
module_refused print_supply_exhausted printNft "$DAVE" "$CAROL" "$payer"
module_refused not_a_master printNft "$BOB" "$CAROL" "$payer"
module_refused nothing_to_transfer transfer "$CAROL" "$BOB" "$payer"
module_refused recipient_not_initialized transfer "$BOB" "$ERIN" "$payer"
module_refused recipient_not_empty transfer "$BOB" "$DAVE" "$payer"
module_refused recipient_definition_mismatch transfer "$BOB" "$OTHER_MASTER" "$payer"
module_refused account_not_empty createNft "$ART" "$ERIN" Again 1 Simple "" "" "$payer"
module_refused account_not_empty initializeHolding "$ART" "$BOB" "$payer"
module_refused invalid_metadata_standard createNft "$ERIN" "$HANK" Bad 1 Fancy "" "" "$payer"
module_refused invalid_uri createNft "$ERIN" "$HANK" Bad 1 Simple "$(printf 'u%.0s' {1..257})" "" "$payer"
module_refused bad_amount createNft "$ERIN" "$HANK" Bad 0 Simple "" "" "$payer"
module_refused duplicate_account_id transfer "$BOB" "$BOB" "$payer"
module_refused holding_definition_mismatch burn "$OTHER" "$BOB" 1 "$payer"
module_refused nothing_to_burn burn "$ART" "$CAROL" 1 "$payer"
module_refused invalid_holding_data inspectHolding "$ART"
module_refused account_read_failed inspectDefinition "$ERIN"

echo "# Refused in simulation (nothing lands)"
# A copy burns exactly 1; the module leaves that to the program.
module_reverted burn "$ART" "$BOB" 2 "$payer"
sleep 10
eventually "bob owned" true owned "$BOB"
eventually "supply" 2 supply "$ART"
# The same burn of 1 lands: the accounts, signers and payer were fine, so the program refused the
# amount.
module_send burn "$ART" "$BOB" 1 "$payer"
eventually "bob owned" false owned "$BOB"
eventually "supply" 1 supply "$ART"

e2e_finish
