#!/usr/bin/env bash
# Runs the e2e suites against a fresh local sequencer: starts a standalone LEZ sequencer in
# RISC Zero dev mode, deploys the programs once, runs each suite against them, and fails if any
# suite failed. CI runs it once per suite, in the E2E jobs.
#
# Usage: LEZ_DIR=<logos-execution-zone checkout> e2e/run.sh [suite...]
#
# The suites are e2e/suites/<suite>.sh; with none named, all of them run. Needs, besides what
# e2e/lib/chain.sh lists: the guests of the programs the suites' `# Programs:` lines name
# (`make build-programs`, or GUEST_DIR), and `spel`, jq, openssl and cargo on PATH (e2e/README.md
# says which versions). Each suite's output lands in $WORK_DIR/logs/<suite>.log, next to the
# sequencer's.
set -euo pipefail

e2e_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib/chain.sh
source "$e2e_dir/lib/chain.sh"

if [ $# -gt 0 ]; then
  suites=("$@")
else
  suites=()
  for f in "$e2e_dir"/suites/*.sh; do suites+=("$(basename "$f" .sh)"); done
fi
for suite in "${suites[@]}"; do
  [ -f "$e2e_dir/suites/$suite.sh" ] || chain_fail "no suite e2e/suites/$suite.sh"
done
for tool in spel jq; do
  command -v "$tool" >/dev/null || chain_fail "missing '$tool' on PATH"
done
# The programs the suites deploy, from each one's `# Programs:` header line (CI's plan reads it
# too, to build only those guests).
programs=()
for suite in "${suites[@]}"; do
  for program in $(sed -n 's/^# Programs: //p' "$e2e_dir/suites/$suite.sh"); do
    [[ " ${programs[*]-} " == *" $program "* ]] || programs+=("$program")
  done
done
guest_dir="${GUEST_DIR:-$(cd "$e2e_dir/.." && pwd)/target/guest}"
for program in ${programs[@]+"${programs[@]}"}; do
  [ -f "$guest_dir/$program.bin" ] \
    || chain_fail "no $guest_dir/$program.bin: run 'make build-programs PROGRAMS=\"${programs[*]}\"'"
done

chain_init
chain_start

# One deployment per program, which every suite reuses: each suite works on fresh accounts.
chain_log "Deploying the programs..."
# spel deploy prints the address on stdout, its progress on stderr. The suites read it from
# $<PROGRAM>_PROGRAM.
for program in ${programs[@]+"${programs[@]}"}; do
  address="$(spel deploy "$guest_dir/$program.bin" --fee-payer "$FEE_PAYER" --no-save \
    2>"$LOG_DIR/deploy-$program.log")" \
    || { tail -40 "$LOG_DIR/deploy-$program.log" >&2; chain_fail "deploying $program failed"; }
  [ -n "$address" ] || chain_fail "deploying $program printed no address (see $LOG_DIR/deploy-$program.log)"
  export "$(echo "$program" | tr '[:lower:]' '[:upper:]')_PROGRAM=$address"
  chain_log "  $program $address"
done

failed=()
for suite in "${suites[@]}"; do
  chain_log "Suite $suite"
  if ! "$e2e_dir/suites/$suite.sh" 2>&1 | tee "$LOG_DIR/$suite.log"; then
    failed+=("$suite")
  fi
done

echo
if [ ${#failed[@]} -gt 0 ]; then
  chain_fail "${#failed[@]} of ${#suites[@]} suites failed: ${failed[*]} (logs in $LOG_DIR)"
fi
chain_log "All ${#suites[@]} suites passed"
