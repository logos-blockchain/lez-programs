# shellcheck shell=bash
# A throwaway local chain for the e2e suites: a standalone LEZ sequencer in RISC Zero dev mode
# and a fresh wallet holding the account LEZ's local genesis funds. Source it, then:
#
#     chain_init      # finds the binaries and configs, claims an empty WORK_DIR
#     chain_start     # starts the sequencer, sets up the wallet, exports FEE_PAYER
#
# chain_start installs an EXIT trap that stops the sequencer.
#
# Environment: LEZ_DIR (a logos-execution-zone checkout at the LEZ version this repo pins;
# required), SEQUENCER_BIN (default $LEZ_DIR/target/release/sequencer_service), WALLET_BIN
# (default $LEZ_DIR/target/release/wallet, else `wallet` on PATH), WORK_DIR (default: a new
# ${TMPDIR:-/tmp}/lez-programs-e2e.XXXXXX per run). Build the binaries with
# `e2e/build-tools.sh lez <LEZ_DIR>`.
#
# Everything (sequencer home, wallet, logs) stays in WORK_DIR. A WORK_DIR you name is emptied
# first, but only if it is empty already or an earlier run's (it holds $E2E_MARKER), and not
# while that run is alive. The sequencer listens on 127.0.0.1:3040, where LEZ's debug wallet
# config points.

# Proofs are faked and not verified: the sequencer, the wallet and spel all read this.
export RISC0_DEV_MODE=1

# LEZ's published test secret for the public account its local genesis funds
# (lez/sequencer/service/networks/local.json). Debug networks only.
LEZ_DEBUG_GENESIS_SECRET="10a26a9aec7d34b82364eeae45c5294dbb0a764b000b94eeb9b58511dc487c4d"
# The sequencer's funding key pays Bedrock inscriptions; standalone mode mocks Bedrock, so any
# key does.
LEZ_DEBUG_FUNDING_KEY="2e03b2eff5a45478e7e79668d2a146cf2c5c7925bce927f2b1c67f2ab4fc0d26"

# Marks WORK_DIR as a run's and holds the run's PID.
E2E_MARKER=.lez-programs-e2e-run

chain_log()  { echo -e "\033[0;32m[e2e]\033[0m $*"; }
chain_fail() { echo -e "\033[0;31m[e2e FAIL]\033[0m $*" >&2; exit 1; }

# chain_step <name> <command...>: log to $LOG_DIR/<name>.log; print its tail on failure.
chain_step() {
  local name="$1"; shift
  "$@" >"$LOG_DIR/$name.log" 2>&1 \
    || { tail -40 "$LOG_DIR/$name.log" >&2; chain_fail "$name failed (see $LOG_DIR/$name.log)"; }
}

# chain_abs <path>: <path>, absolute.
chain_abs() { case "$1" in /*) echo "$1" ;; *) echo "$PWD/$1" ;; esac; }

# Empties WORK_DIR (absolute, existing) for this run, unless it holds something else.
chain_claim_work_dir() {
  local marker="$WORK_DIR/$E2E_MARKER" pid
  if [ -f "$marker" ]; then
    pid="$(cat "$marker")"
    if [ -n "$pid" ] && [ "$pid" != $$ ] && kill -0 "$pid" 2>/dev/null; then
      chain_fail "$WORK_DIR is in use by the run with PID $pid: wait for it, or pick another WORK_DIR"
    fi
  elif [ -n "$(ls -A "$WORK_DIR")" ]; then
    chain_fail "$WORK_DIR isn't empty and isn't an e2e run's (no $E2E_MARKER): pick another WORK_DIR"
  fi
  find "$WORK_DIR" -mindepth 1 -maxdepth 1 -exec rm -rf {} +
  echo $$ >"$marker"
}

chain_init() {
  [ -n "${LEZ_DIR:-}" ] || chain_fail "set LEZ_DIR to a logos-execution-zone checkout"
  LEZ_DIR="$(cd "$LEZ_DIR" && pwd)"
  SEQUENCER_BIN="$(chain_abs "${SEQUENCER_BIN:-$LEZ_DIR/target/release/sequencer_service}")"
  [ -x "$SEQUENCER_BIN" ] \
    || chain_fail "no sequencer at $SEQUENCER_BIN (cargo build --release --features standalone -p sequencer_service in LEZ_DIR)"
  if [ -z "${WALLET_BIN:-}" ]; then
    if [ -x "$LEZ_DIR/target/release/wallet" ]; then WALLET_BIN="$LEZ_DIR/target/release/wallet"
    else WALLET_BIN="$(command -v wallet || true)"; fi
  fi
  [ -n "$WALLET_BIN" ] && [ -x "$WALLET_BIN" ] || chain_fail "no wallet (cargo build --release -p wallet in LEZ_DIR)"
  WALLET_BIN="$(chain_abs "$WALLET_BIN")"
  SEQ_TEMPLATE="$LEZ_DIR/lez/sequencer/service/networks/local.json"
  WALLET_TEMPLATE="$LEZ_DIR/lez/wallet/configs/debug/wallet_config.json"
  [ -f "$SEQ_TEMPLATE" ] || chain_fail "no sequencer config at $SEQ_TEMPLATE"
  [ -f "$WALLET_TEMPLATE" ] || chain_fail "no wallet config at $WALLET_TEMPLATE"
  chain_log "LEZ $(git -C "$LEZ_DIR" describe --tags --always 2>/dev/null || echo '?') at $LEZ_DIR"

  # Before touching WORK_DIR: a run already using these ports may be using it too.
  # Another sequencer on them would also answer for ours, and the suites would run on its chain.
  local port
  for port in 3040 9000; do
    if (exec 3<>"/dev/tcp/127.0.0.1/$port") 2>/dev/null; then
      chain_fail "127.0.0.1:$port is in use (a sequencer already running?): stop it first"
    fi
  done

  # Absolute: the sequencer starts from inside it, and spel from elsewhere.
  if [ -n "${WORK_DIR:-}" ]; then
    mkdir -p "$WORK_DIR"
    WORK_DIR="$(cd "$WORK_DIR" && pwd)"
  else
    WORK_DIR="$(cd "$(mktemp -d "${TMPDIR:-/tmp}/lez-programs-e2e.XXXXXX")" && pwd)"
  fi
  chain_claim_work_dir
  chain_log "Work dir: $WORK_DIR"
  LOG_DIR="$WORK_DIR/logs"
  mkdir -p "$LOG_DIR" "$WORK_DIR/bin"
  # The suites call `wallet`: make it this one.
  ln -s "$WALLET_BIN" "$WORK_DIR/bin/wallet"
  export PATH="$WORK_DIR/bin:$PATH"
}

chain_stop() {
  if [ -n "${SEQ_PID:-}" ] && kill -0 "$SEQ_PID" 2>/dev/null; then
    kill "$SEQ_PID" 2>/dev/null || true
    wait "$SEQ_PID" 2>/dev/null || true
  fi
}

chain_start() {
  chain_log "Starting the sequencer..."
  local home="$WORK_DIR/sequencer"
  chain_step sequencer-setup "$SEQUENCER_BIN" setup "$home" --config "$SEQ_TEMPLATE" \
    --funding-public-key "$LEZ_DEBUG_FUNDING_KEY" --create-channel
  (cd "$home" && RUST_LOG=info,risc0_zkvm=warn exec "$SEQUENCER_BIN" start "$home") \
    >"$LOG_DIR/sequencer.log" 2>&1 &
  SEQ_PID=$!
  trap chain_stop EXIT

  export LEE_WALLET_HOME_DIR="$WORK_DIR/wallet"
  export LEE_WALLET_PASSWORD=e2e
  mkdir -p "$LEE_WALLET_HOME_DIR"
  # LEZ's debug config sleeps 30s between polls, so every transaction would take at least that.
  # seq_tx_poll_max_blocks counts polls, not blocks: 210 keeps the 7 minutes it waits in total.
  jq '.seq_poll_timeout = "2s" | .seq_tx_poll_max_blocks = 210' "$WALLET_TEMPLATE" \
    >"$LEE_WALLET_HOME_DIR/wallet_config.json"

  local _
  for _ in $(seq 1 60); do
    kill -0 "$SEQ_PID" 2>/dev/null || { tail -30 "$LOG_DIR/sequencer.log" >&2; chain_fail "the sequencer exited"; }
    wallet check-health >"$LOG_DIR/health.log" 2>&1 && break
    sleep 2
  done
  wallet check-health >"$LOG_DIR/health.log" 2>&1 \
    || { cat "$LOG_DIR/health.log" >&2; chain_fail "the sequencer isn't healthy"; }

  FEE_PAYER="$(wallet account import public --secret "$LEZ_DEBUG_GENESIS_SECRET" 2>&1 \
    | sed -n 's/.*Imported public account Public\/\([A-Za-z0-9]*\).*/\1/p' | tail -1)"
  [ -n "$FEE_PAYER" ] || chain_fail "couldn't import the funded debug account"
  export FEE_PAYER
  chain_log "Fee payer: $FEE_PAYER"
}
