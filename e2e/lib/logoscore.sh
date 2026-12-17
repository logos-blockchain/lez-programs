# shellcheck shell=bash
# What the module suites (modules/<module>/tests/e2e/<suite>.sh) share: they drive a Logos core
# module and lez_core through a headless logoscore daemon (logosctl), on the chain and wallet
# lib/common.sh sets up. A suite sources lib/common.sh and this, then calls:
#
#     e2e_init nix
#     logoscore_init <module>                      # builds logosctl and the dev installs
#     A="$(new_account)"; ...                      # its accounts, with the wallet CLI
#     logoscore_start [VAR=value...]               # starts the daemon with VARs set, opens lez_core
#     module_send ...; module_refused ...; eventually ...
#     e2e_finish
#
# lez_core opens a copy of the wallet, taken in logoscore_start: create every account before it.
# The copy keeps the wallet CLI and lez_core from writing the same storage, while new accounts
# still come from the shared wallet, so other suites don't derive them again.
#
# Environment: LOGOSCTL (a logosctl binary) and E2E_MODULES (a directory holding the lez_core/
# and <module>/ dev installs) skip the nix builds. LOGOSCORE_CLI is the flake logosctl is built
# from (default: a pinned revision, so a rerun builds the same CLI). E2E_WAIT (default 90) is how
# long a check waits for a transaction's effect, in seconds. LEE_WALLET_PASSWORD is the wallet's
# password.

# The logoscore CLI revision the module suites run against.
LOGOSCORE_CLI="${LOGOSCORE_CLI:-github:logos-co/logos-logoscore-cli/fb59b86edcf33548c3f73c55cce20921919f281c}"

# logoscore_init <module>: builds logosctl, and the module's and lez_core's dev installs (the
# lez_core rev the root flake pins), unless LOGOSCTL and E2E_MODULES name them.
logoscore_init() {
  logoscore_module="$1"
  wait_secs="${E2E_WAIT:-90}"
  daemon_started=0
  trap 'logoscore_exit $?' EXIT
  # The bare account id the module takes for the fee payer.
  payer="$(id_of "$wallet_fee_payer" 2>"$log" | tail -n1)" \
    || { cat "$log" >&2; echo "no account id for $FEE_PAYER" >&2; exit 1; }
  [ -n "$payer" ] || { cat "$log" >&2; echo "no account id for $FEE_PAYER" >&2; exit 1; }

  if [ -z "${LOGOSCTL:-}" ]; then
    echo "  building logosctl..." >&2
    LOGOSCTL="$(logoscore_nix_build "$LOGOSCORE_CLI")/bin/logosctl"
  fi
  modules_dir="$work/modules"
  mkdir -p "$modules_dir"
  if [ -n "${E2E_MODULES:-}" ]; then
    cp -RL "$E2E_MODULES/." "$modules_dir/"
  else
    local rev install lez
    rev="$(grep -oE 'logos-execution-zone-module\?rev=[0-9a-f]{40}' "$repo_root/flake.nix" | head -n1 | cut -d= -f2)" \
      || { echo "no lez_core rev in flake.nix" >&2; exit 1; }
    [ -n "$rev" ] || { echo "no lez_core rev in flake.nix" >&2; exit 1; }
    echo "  building $logoscore_module and lez_core ${rev:0:8}..." >&2
    # logosctl's dev build loads only `*-dev` module variants: the `install` outputs, not
    # `install-portable`.
    install="$(logoscore_nix_build "$repo_root#${logoscore_module//_/-}-install")"
    lez="$(logoscore_nix_build "github:logos-blockchain/logos-execution-zone-module?rev=$rev#install")"
    cp -RL "$install/modules/." "$lez/modules/." "$modules_dir/"
  fi
  # Copies out of the nix store are read-only, and the work dir must be removable.
  chmod -R u+w "$modules_dir"
  [ -d "$modules_dir/lez_core" ] && [ -d "$modules_dir/$logoscore_module" ] \
    || { echo "$modules_dir needs lez_core/ and $logoscore_module/" >&2; exit 1; }
}

logoscore_nix_build() {
  nix build --accept-flake-config --no-link --print-out-paths "$@" 2>"$log" \
    || { tail -40 "$log" >&2; echo "nix build $* failed" >&2; exit 1; }
}

# new_account: a fresh public account in the wallet; prints its id.
new_account() {
  wallet account new public </dev/null 2>"$log" \
    | sed -n 's/.*account_id Public\/\([1-9A-HJ-NP-Za-km-z]*\).*/\1/p' | tail -n1 \
    | grep . || { cat "$log" >&2; echo "wallet account new failed" >&2; exit 1; }
}

ctl() { "$LOGOSCTL" --config-dir "$work/session" "$@"; }

# logoscore_start [VAR=value...]: starts the daemon with VARs in its environment, loads
# lez_core and the module, and opens lez_core on a copy of the wallet, synced to the chain.
logoscore_start() {
  local wallet_copy="$work/lez-wallet" out height
  cp -R "$LEE_WALLET_HOME_DIR" "$wallet_copy"
  mkdir -p "$work/session/modules"
  cp -R "$modules_dir/." "$work/session/modules/"
  env "$@" "$LOGOSCTL" --config-dir "$work/session" -D -d >"$log" 2>&1 \
    || { cat "$log" >&2; echo "logoscore didn't start" >&2; exit 1; }
  daemon_started=1
  ctl module load lez_core >"$log" 2>&1 && ctl module load "$logoscore_module" >>"$log" 2>&1 \
    || { cat "$log" >&2; echo "loading the modules failed" >&2; exit 1; }
  # force_rpc: the sequencer is external.
  out="$(call lez_core open "$wallet_copy/wallet_config.json" "$wallet_copy/storage.json" \
    "${LEE_WALLET_PASSWORD:-}" true)" || { echo "lez_core open failed: $out" >&2; exit 1; }
  [ "$(jq -r .result <<<"$out")" = 0 ] || { echo "lez_core open failed: $out" >&2; exit 1; }
  # lez_core answers 0 when it can't read the height, and the programs are deployed by now.
  out="$(call lez_core get_current_block_height)" \
    || { echo "lez_core get_current_block_height failed: $out" >&2; exit 1; }
  height="$(jq -r .result <<<"$out")"
  [[ "$height" =~ ^[1-9][0-9]*$ ]] \
    || { echo "lez_core get_current_block_height: no block height in $out" >&2; exit 1; }
  # sync_to_block answers the wallet's status, 0 on success.
  out="$(call lez_core sync_to_block "$height")" \
    || { echo "lez_core sync_to_block $height failed: $out" >&2; exit 1; }
  [ "$(jq -r .result <<<"$out")" = 0 ] \
    || { echo "lez_core sync_to_block $height failed: $out" >&2; exit 1; }
}

# The suite's exit: stops the daemon, then removes the work dir.
logoscore_exit() {
  logoscore_stop "$1"
  rm -rf "$work"
}

# logoscore_stop <exit status>: stops the daemon. After a failed check or an abort (a nonzero
# exit, which can come before any check fails), prints the end of its log first.
logoscore_stop() {
  [ "${daemon_started:-0}" = 1 ] || return 0
  if { [ "${1:-0}" != 0 ] || [ "${failed:-0}" != 0 ]; } && [ -f "$work/session/logs/daemon.log" ]; then
    echo "--- end of the logoscore daemon log"
    tail -60 "$work/session/logs/daemon.log"
  fi
  ctl --timeout 15000 daemon stop >/dev/null 2>&1 || true
}

# call <module> <method> <args...>: the method's JSON answer. call_timeout_ms (default 300000)
# bounds the call.
call() { ctl --timeout "${call_timeout_ms:-300000}" call "$@" | tail -n1; }
module_call() { call "$logoscore_module" "$@"; }

# eventually <description> <expected> <getter...>: polls until the getter prints expected, within
# E2E_WAIT. Each call gets only the time left, and a failed call is retried like a wrong answer.
eventually() {
  local description="$1" expected="$2" got="" deadline remaining
  shift 2
  deadline=$((SECONDS + wait_secs))
  while remaining=$((deadline - SECONDS)); [ "$remaining" -gt 0 ]; do
    got="$(call_timeout_ms=$((remaining * 1000)) "$@" 2>/dev/null)" || got="(the call failed)"
    if [ "$SECONDS" -le "$deadline" ] && [ "$got" = "$expected" ]; then
      pass "$description = $expected"
      return
    fi
    sleep 3
  done
  echo "expected '$expected', got '$got' after ${wait_secs}s" >"$log"
  fail "$description"
}

# module_send <method> <args...>: the module must send a transaction.
module_send() {
  local out
  if ! out="$(module_call "$@")"; then
    echo "the call failed: $out" >"$log"
    fail "$1"
    return
  fi
  if [ "$(jq -r .result.status <<<"$out")" = ok ] && [ -n "$(jq -r '.result.transactionId // empty' <<<"$out")" ]; then
    pass "$1 sent"
  else
    echo "$out" >"$log"
    fail "$1"
  fi
}

# module_refused <error> <method> <args...>: the module must answer with that error.
module_refused() {
  local expected="$1" out
  shift
  if ! out="$(module_call "$@")"; then
    echo "the call failed: $out" >"$log"
    fail "$1 refused: $expected"
    return
  fi
  if [ "$(jq -r .result.error <<<"$out")" = "$expected" ]; then
    pass "$1 refused: $expected"
  else
    echo "$out" >"$log"
    fail "$1 refused: $expected"
  fi
}

# module_reverted <method> <args...>: the module must send, and the wallet's simulation must
# revert it. lez_core reports only the wallet's error code: 26 is WouldRevert, a send that
# reverted in simulation (not a payer, key or network failure).
module_reverted() {
  local out
  if ! out="$(module_call "$@")"; then
    echo "the call failed: $out" >"$log"
    fail "$1 reverted in simulation"
    return
  fi
  if [ "$(jq -r .result.error <<<"$out")" = transaction_refused ] \
    && [[ "$(jq -r '.result.reason // ""' <<<"$out")" == *"wallet FFI error 26" ]]; then
    pass "$1 reverted in simulation"
  else
    echo "$out" >"$log"
    fail "$1 reverted in simulation"
  fi
}
