#!/usr/bin/env bash
# token_module through a headless logoscore daemon: create, initialize, transfer, burn, mint, the
# mint authority, the wallet listing, and the refusals the module answers before sending or the
# wallet's simulation returns. Every step is checked on chain through the module's own inspect
# calls.
#
# e2e/run.sh starts a local sequencer and runs every suite against it. To run this one against
# a sequencer of your own, with `spel`, the LEZ `wallet`, jq and nix on PATH:
#
#   FEE_PAYER=<funded public account> LEE_WALLET_HOME_DIR=<wallet> \
#     modules/token/tests/e2e/token-module.sh
#
# TOKEN_PROGRAM reuses a deployed program instead of deploying target/guest/token.bin. The module
# then checks no binary against it unless TOKEN_PROGRAM_BIN names the one deployed there, behind
# an immutable header. e2e/lib/logoscore.sh lists the rest.
#
# Programs: token
set -euo pipefail

e2e_lib="$(dirname "${BASH_SOURCE[0]}")/../../../../e2e/lib"
source "$e2e_lib/common.sh"
source "$e2e_lib/logoscore.sh"
e2e_init nix
logoscore_init token_module

echo "# Program"
token_program="$(program_address token)"
token_bin="$(program_binary token)"
echo "  token $token_program${token_bin:+ ($token_bin)}"

echo "# Accounts"
DEF="$(new_account)"
ALICE="$(new_account)"
BOB="$(new_account)"
MINTER="$(new_account)"
OTHER="$(new_account)"        # a second token's definition
OTHER_HOLDING="$(new_account)"
CAROL="$(new_account)"        # stays fresh
DAVE="$(new_account)"         # stays fresh
OUTSIDE="$(od -An -tx1 -N32 /dev/urandom | tr -d ' \n')"  # not in the wallet
for name in DEF ALICE BOB MINTER OTHER OTHER_HOLDING CAROL DAVE OUTSIDE; do
  printf '  %-13s %s\n' "$name" "${!name}"
done

# The module checks the binary against the deployed program, when the binary is known to be it.
binary=()
[ -n "$token_bin" ] && binary=("TOKEN_PROGRAM_BIN=$token_bin")
logoscore_start "TOKEN_PROGRAM_ID=$token_program" ${binary[@]+"${binary[@]}"}

supply() { module_call inspectDefinition "$1" | jq -r '.result.definition.totalSupplyRaw // "-"'; }
# `none` only for a decoded definition without an authority: a failed read is `-`.
authority() {
  module_call inspectDefinition "$1" | jq -r '
    if .result.status == "ok" and (.result.definition.name | type) == "string"
    then .result.definition.mintAuthorityId // "none" else "-" end'
}
balance() { module_call inspectHolding "$1" | jq -r '.result.holding.balanceRaw // "-"'; }

echo "# Program info"
# With a binary, an ImageID shows the module checked it against the deployed header.
out="$(module_call programInfo)" || true
if [ "$(jq -r .result.status <<<"$out")" = ok ] \
  && { [ -z "$token_bin" ] || [ -n "$(jq -r '.result.imageIdHex // empty' <<<"$out")" ]; }; then
  pass "programInfo"
else
  echo "$out" >"$log"
  fail "programInfo"
fi

echo "# Create, initialize, transfer, burn, mint"
module_send createFungible "$DEF" "$ALICE" Pebble 1000 self "$payer"
eventually "supply" 1000 supply "$DEF"
eventually "alice" 1000 balance "$ALICE"
module_send initializeHolding "$DEF" "$BOB" "$payer"
eventually "bob" 0 balance "$BOB"
module_send transfer "$ALICE" "$BOB" 300 "$payer"
eventually "alice" 700 balance "$ALICE"
eventually "bob" 300 balance "$BOB"
module_send burn "$DEF" "$ALICE" 100 "$payer"
eventually "alice" 600 balance "$ALICE"
eventually "supply" 900 supply "$DEF"
module_send mint "$DEF" "$BOB" 50 "$payer"
eventually "bob" 350 balance "$BOB"
eventually "supply" 950 supply "$DEF"

echo "# Wallet listing"
# listed <id> <accountType>: the last listing has that row. A holding's row also names its
# definition, so matching an id anywhere in the reply proves nothing.
listed() {
  jq -e --arg id "$1" --arg type "$2" \
    '.result.status == "ok" and any(.result.accounts[]; .accountId == $id and .accountType == $type)' \
    <<<"$out" >/dev/null
}
out="$(module_call walletTokenAccounts)" || true
if listed "$DEF" definition && listed "$ALICE" holding && listed "$BOB" holding; then
  pass "walletTokenAccounts lists the definition and both holdings"
else
  echo "$out" >"$log"
  fail "walletTokenAccounts lists the definition and both holdings"
fi

echo "# Authority"
module_send setAuthority "$DEF" "$MINTER" "$payer"
eventually "authority" "$MINTER" authority "$DEF"
module_send mintWithAuthority "$DEF" "$ALICE" "$MINTER" 25 "$payer"
eventually "alice" 625 balance "$ALICE"
eventually "supply" 975 supply "$DEF"
module_send setAuthorityWithAuthority "$DEF" "$MINTER" "$BOB" "$payer"
eventually "authority" "$BOB" authority "$DEF"
# An authority that holds the token mints into its own holding.
module_send mintWithAuthority "$DEF" "$BOB" "$BOB" 5 "$payer"
eventually "bob" 355 balance "$BOB"
eventually "supply" 980 supply "$DEF"
module_send setAuthorityWithAuthority "$DEF" "$BOB" self "$payer"
eventually "authority" "$DEF" authority "$DEF"

echo "# A second token"
module_send createFungible "$OTHER" "$OTHER_HOLDING" Other 10 none "$payer"
eventually "other supply" 10 supply "$OTHER"
eventually "other holding" 10 balance "$OTHER_HOLDING"

echo "# Refused before sending"
module_refused recipient_not_initialized transfer "$ALICE" "$CAROL" 1 "$payer"
module_refused recipient_not_initialized transfer "$ALICE" "$DEF" 1 "$payer"
module_refused recipient_definition_mismatch transfer "$ALICE" "$OTHER_HOLDING" 1 "$payer"
module_refused recipient_not_initialized mint "$DEF" "$CAROL" 1 "$payer"
module_refused recipient_definition_mismatch mint "$DEF" "$OTHER_HOLDING" 1 "$payer"
module_refused recipient_not_initialized mintWithAuthority "$DEF" "$CAROL" "$MINTER" 1 "$payer"
module_refused recipient_definition_mismatch mintWithAuthority "$DEF" "$OTHER_HOLDING" "$MINTER" 1 "$payer"
module_refused account_not_empty createFungible "$DEF" "$CAROL" Again 1 self "$payer"
module_refused account_not_owned createFungible "$OUTSIDE" "$CAROL" Again 1 self "$payer"
module_refused account_not_owned initializeHolding "$DEF" "$OUTSIDE" "$payer"
module_refused duplicate_account_id transfer "$ALICE" "$ALICE" 1 "$payer"
module_refused invalid_authority mintWithAuthority "$DEF" "$BOB" not-an-id 1 "$payer"
# Bob is mentioned but doesn't sign a transfer to him, so he can't pay for it.
module_refused invalid_fee_payer transfer "$ALICE" "$BOB" 1 "$BOB"
module_refused invalid_holding_data inspectHolding "$DEF"
module_refused account_read_failed inspectDefinition "$DAVE"

echo "# Refused in simulation (nothing lands)"
# DEF is its own authority again, so the minter no longer may.
module_reverted mintWithAuthority "$DEF" "$ALICE" "$MINTER" 1 "$payer"
module_reverted transfer "$ALICE" "$BOB" 99999 "$payer"
sleep 10
eventually "supply" 980 supply "$DEF"
eventually "alice" 625 balance "$ALICE"
eventually "bob" 355 balance "$BOB"

echo "# Revoke"
module_send setAuthority "$DEF" none "$payer"
eventually "authority" none authority "$DEF"
module_reverted mint "$DEF" "$BOB" 1 "$payer"

e2e_finish
