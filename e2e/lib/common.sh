# shellcheck shell=bash
# What the e2e suites share: prerequisites, a work dir with a spel.toml, and steps that count
# passes and failures. A suite sources it, then calls:
#
#     e2e_init [--private] <tool>...   # checks the environment, creates the work dir
#     ...                              # deploy, send, expect, ...
#     e2e_finish                       # prints the tally; fails if a step failed
#
# Needs FEE_PAYER (a funded public account) and LEE_WALLET_HOME_DIR (a wallet holding its key).
# STEP_TIMEOUT (default 300) fails a step that takes longer, in seconds. --private also needs
# RISC0_DEV_MODE=1 and reads PRIVATE_FEE_BUDGET (default 1000000000), the native balance each
# private account gets for its fees.

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

e2e_init() {
  local private=0 tool
  if [ "${1:-}" = --private ]; then private=1; shift; fi
  : "${FEE_PAYER:?set FEE_PAYER to a funded public account in the wallet}"
  : "${LEE_WALLET_HOME_DIR:?set LEE_WALLET_HOME_DIR to the wallet directory}"
  [ -d "$LEE_WALLET_HOME_DIR" ] || { echo "no wallet directory $LEE_WALLET_HOME_DIR" >&2; exit 1; }
  # Absolute: spel runs from the work dir.
  LEE_WALLET_HOME_DIR="$(cd "$LEE_WALLET_HOME_DIR" && pwd)"
  export LEE_WALLET_HOME_DIR
  step_timeout="${STEP_TIMEOUT:-300}"
  fee_budget="${PRIVATE_FEE_BUDGET:-1000000000}"
  if [ "$private" = 1 ] && [ "${RISC0_DEV_MODE:-}" != 1 ]; then
    echo "set RISC0_DEV_MODE=1, and start the sequencer with it: real proving takes tens of minutes per private call" >&2
    exit 1
  fi
  for tool in spel wallet jq "$@"; do
    command -v "$tool" >/dev/null || { echo "missing '$tool' on PATH" >&2; exit 1; }
  done
  # The wallet reads a bare string as a label; an account id needs its privacy prefix there.
  wallet_fee_payer="$FEE_PAYER"
  case "$FEE_PAYER" in
    */*) ;;
    *) wallet account id --account-id "$FEE_PAYER" >/dev/null 2>&1 || wallet_fee_payer="Public/$FEE_PAYER" ;;
  esac

  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT
  log="$work/last.log"
  passed=0
  failed=0
}

e2e_finish() {
  echo
  echo "$passed passed, $failed failed"
  [ "$failed" = 0 ]
}

pass() { passed=$((passed + 1)); echo "  ✓ $1"; }
fail() { failed=$((failed + 1)); echo "  ✗ $1"; sed 's/^/      /' "$log"; }

# Run spel from the work dir, where the suite's spel.toml lives.
spel_() { (cd "$work" && spel "$@"); }

# use_program <name> <address>: name a program in the work dir's spel.toml, with its IDL from
# artifacts/. spel matches the name to the IDL's.
use_program() {
  cat >>"$work/spel.toml" <<EOF
[programs.$1]
address = "$2"
idl = "$repo_root/artifacts/$1-idl.json"

EOF
}

# deploy <program> <binary>: print the address of a fresh deployment. Immutable, as e2e/run.sh
# deploys: a module checks a binary only against an immutable header.
deploy() {
  local program="$1" bin="$2"
  [ -f "$bin" ] || { echo "no $program binary at $bin: run 'make build-programs'" >&2; exit 1; }
  echo "  deploying $program ($bin)..." >&2
  spel deploy "$bin" --fee-payer "$FEE_PAYER" --immutable --no-save 2>"$log" \
    || { cat "$log" >&2; exit 1; }
}

# The variable naming a deployed program's address: TOKEN_MINT_AUTHORITY_PROGRAM for
# token_mint_authority.
program_var() { echo "$(echo "$1" | tr '[:lower:]' '[:upper:]')_PROGRAM"; }

# program_address <program>: the address in $<PROGRAM>_PROGRAM (a deployed program; e2e/run.sh
# sets it), else a fresh deployment of $GUEST_DIR/<program>.bin (default target/guest/).
program_address() {
  local var
  var="$(program_var "$1")"
  if [ -n "${!var:-}" ]; then echo "${!var}"; else deploy "$1" "${GUEST_DIR:-$repo_root/target/guest}/$1.bin"; fi
}

# program_binary <program>: the binary deployed as <program>, when it is known: $<PROGRAM>_PROGRAM_BIN
# (e2e/run.sh sets it to the binary it deployed), else, when program_address deploys it, the
# binary it deploys. Prints nothing for a reused $<PROGRAM>_PROGRAM without its binary: a local
# build may not be what was deployed.
program_binary() {
  local var bin_var
  var="$(program_var "$1")"
  bin_var="${var}_BIN"
  if [ -n "${!bin_var:-}" ]; then
    echo "${!bin_var}"
  elif [ -z "${!var:-}" ]; then
    echo "${GUEST_DIR:-$repo_root/target/guest}/$1.bin"
  fi
}

# Kills a process and everything it started.
kill_tree() {
  local child
  for child in $(pgrep -P "$1" 2>/dev/null); do kill_tree "$child"; done
  kill "$1" 2>/dev/null || true
}

# run <description> <expected exit> <command...>: 0 changed state, 2 included or simulated but
# refused, 1 refused by spel or the wallet before sending. A step whose transaction never
# settles would otherwise wait forever.
run() {
  local description="$1" expected="$2"
  shift 2
  local code=0 waited=0 pid
  "$@" >"$log" 2>&1 &
  pid=$!
  while kill -0 "$pid" 2>/dev/null; do
    if [ "$waited" -ge "$step_timeout" ]; then
      kill_tree "$pid"
      wait "$pid" 2>/dev/null || true
      echo "timed out after ${step_timeout}s" >>"$log"
      fail "$description (timed out)"
      return
    fi
    sleep 1
    waited=$((waited + 1))
  done
  wait "$pid" || code=$?
  if [ "$code" = "$expected" ]; then pass "$description"; else fail "$description (exit $code, expected $expected)"; fi
}

# send <description> <expected exit> <spel args...>: a public call; FEE_PAYER pays.
send() {
  local description="$1" expected="$2"
  shift 2
  run "$description" "$expected" spel_ --fee-payer "$FEE_PAYER" "$@"
}

# send_private <description> <expected exit> <spel args...>: a private call; spel picks the
# private fee payer (a private --signer, else one of the wallet's private accounts).
send_private() {
  local description="$1" expected="$2"
  shift 2
  run "$description" "$expected" spel_ "$@"
}

# refused <description> <spel args...>: spel itself must refuse before sending. Follow it with
# `because`, so that a crash or a typo doesn't pass for the refusal.
refused() {
  local description="$1"
  shift
  if spel_ "$@" >"$log" 2>&1; then fail "$description (accepted)"; else pass "$description"; fi
}

# because <reason>: the step just refused said why, in the program's words.
because() {
  if grep -qF -- "$1" "$log"; then pass "  ...because: $1"; else fail "  ...because: $1"; fi
}

# expect <description> <ACCOUNT@PROGRAM> <jq filter> <expected value>
expect() {
  local description="$1" actor="$2" filter="$3" expected="$4" actual
  actual="$(spel_ inspect "$actor" 2>"$log" | jq -r "$filter" 2>>"$log")" || actual="<error>"
  if [ "$actual" = "$expected" ]; then
    pass "$description"
  else
    echo "inspect $actor | jq '$filter' gave '$actual', expected '$expected'" >>"$log"
    fail "$description"
  fi
}

# The account id behind a wallet label.
id_of() { wallet account id --account-id "$1"; }

# fund_private <account>...: give each private account its fee budget from FEE_PAYER, and stop
# the suite if any can't pay, since every private step would fail.
fund_private() {
  local account
  for account in "$@"; do
    run "fund $account with $fee_budget native" 0 wallet auth-transfer send \
      --from "$wallet_fee_payer" --to "$account" --amount "$fee_budget"
  done
  run "sync private accounts" 0 wallet account sync-private --yes
  # The wallet pays a later funding transfer's fee from a private account it already funded, so
  # only check that each one can pay.
  for account in "$@"; do
    expect "$account has native balance for its fees" "$account@native" \
      '(.balance | tonumber) > 0' true
  done
  if [ "$failed" != 0 ]; then
    echo "the private accounts have no fee budget, so every private step would fail: stopping" >&2
    echo "(a wallet with private accounts from another chain fails like this: use a fresh wallet)" >&2
    exit 1
  fi
}

# The position of the latest pending message to <label>'s actor under <program address>.
pending_position() {
  local to program
  to="$(id_of "$1")" program="$2"
  wallet pending list 2>>"$log" \
    | sed -n "s/^Message \([0-9]*\): to $to at program $program,.*/\1/p" \
    | tail -n 1
}

# receive <description> <expected exit> <label> <program address>: apply the latest pending
# message to <label>, as `wallet pending receive` does.
receive() {
  local description="$1" expected="$2" label="$3" program="$4" position
  position="$(pending_position "$label" "$program")"
  if [ -z "$position" ]; then
    wallet pending list >"$log" 2>&1 || true
    echo "no pending message to $label at program $program" >>"$log"
    fail "$description"
    return
  fi
  run "$description (message $position)" "$expected" wallet pending receive --position "$position"
}

# faucet_pdas: build the faucet crate's PDA examples, which pda <example> <args...> runs. The
# faucet's PDAs hash a domain with account ids, so they come from the crate, not
# `spel pda`.
faucet_pdas() {
  cargo build -q --manifest-path "$repo_root/Cargo.toml" -p token_mint_authority_program --examples
  examples="$(cargo metadata -q --format-version 1 --manifest-path "$repo_root/Cargo.toml" \
    --no-deps | jq -r .target_directory)/debug/examples"
}
pda() { "$examples/$1" "${@:2}" | sed -n 's/^base58: *//p'; }

# The clock actor, clock_core::clock_actor(): a fixed account, holding state only under the
# clock program, whose id changes between LEZ versions, so it is read from the chain.
find_clock_actor() {
  local account=4BdcjoXkq786TMWcBGGHqcxeLYMZmn17rL4eM9ZyRWNT programs
  programs="$(spel_ inspect "$account" 2>"$log" | jq -r 'keys[]' 2>>"$log")" || programs=""
  if [ -z "$programs" ] || [ "$(wc -l <<<"$programs")" -ne 1 ] || [ "$programs" = null ]; then
    { echo "expected the clock account $account to hold state under one program, found:"
      echo "${programs:-(none)}"; cat "$log"; } >&2
    exit 1
  fi
  echo "$account@$programs"
}
