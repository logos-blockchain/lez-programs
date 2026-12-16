#!/usr/bin/env bash

set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd -P)"
output_dir="${TOKEN_E2E_OUTPUT:-${repo_root}/.3esmit/projects/lez-programs/docs/token-basecamp-e2e}"
run_root="${TOKEN_E2E_RUN_ROOT:-$(mktemp -d "${TMPDIR:-/tmp}/token-basecamp-e2e.XXXXXX")}"
inspector_port="${QML_INSPECTOR_PORT:-3768}"
basecamp_pid=""

# The tests submit real transactions, so they need a prepared, funded wallet (by
# default the one setup-amm-testnet.sh restores) and the deployed programs'
# addresses. Since LEZ v0.2.5 a program's address is the header account it was
# deployed to, which no binary can supply. Unset, each is read from a wallet
# label, `token-header` and `nft-header`, both of which setup-amm-testnet.sh
# deploys. A program without either is left unset: only the tests that use it
# fail. Arguments go to the test runner: a filter on test names, e.g. `self`.
wallet_home="${TOKEN_E2E_WALLET_HOME:-${repo_root}/apps/amm/tests/testnet/.wallet}"
if [[ ! -f "${wallet_home}/wallet_config.json" || ! -f "${wallet_home}/storage.json" ]]; then
  printf 'Prepared wallet is missing wallet_config.json or storage.json: %s\n' "${wallet_home}" >&2
  printf 'Run apps/amm/tests/testnet/setup-amm-testnet.sh or set TOKEN_E2E_WALLET_HOME\n' >&2
  exit 2
fi

# program_id_from_label <variable> <label>: sets <variable> from the wallet label
# unless it is already set. A missing label leaves it unset.
program_id_from_label() {
  local variable="$1" label="$2"
  if [[ -n "${!variable:-}" ]]; then
    return
  fi
  local wallet_bin="${TOKEN_E2E_WALLET:-wallet}"
  if ! command -v "${wallet_bin}" >/dev/null; then
    printf 'Wallet CLI not found: %s (set TOKEN_E2E_WALLET or %s)\n' "${wallet_bin}" "${variable}" >&2
    exit 2
  fi
  local lookup wallet_status=0
  lookup="$(LEE_WALLET_HOME_DIR="${wallet_home}" "${wallet_bin}" \
    account id --account-id "${label}" 2>&1)" || wallet_status=$?
  if (( wallet_status != 0 )); then
    if [[ "${lookup}" == *"No account found for label"* ]]; then
      printf '%s unset: no %s account in %s; tests that use it will fail\n' \
        "${variable}" "${label}" "${wallet_home}" >&2
      return
    fi
    printf 'Wallet CLI failed (exit %d) looking up %s in %s:\n%s\n' \
      "${wallet_status}" "${label}" "${wallet_home}" "${lookup}" >&2
    exit 2
  fi
  local id
  id="$(grep -oE '[1-9A-HJ-NP-Za-km-z]{32,44}' <<<"${lookup}" | head -n1 || true)"
  if [[ -z "${id}" ]]; then
    printf 'Wallet CLI printed no account id for %s:\n%s\n' "${label}" "${lookup}" >&2
    exit 2
  fi
  printf -v "${variable}" '%s' "${id}"
}
program_id_from_label TOKEN_PROGRAM_ID token-header
program_id_from_label NFT_PROGRAM_ID nft-header
export TOKEN_PROGRAM_ID NFT_PROGRAM_ID
# Optional: the module checks it is the bytecode deployed at TOKEN_PROGRAM_ID.
if [[ -n "${TOKEN_PROGRAM_BIN:-}" && ( ! -r "${TOKEN_PROGRAM_BIN}" || ! -s "${TOKEN_PROGRAM_BIN}" ) ]]; then
  printf 'Token program binary is missing or unreadable: %s\n' "${TOKEN_PROGRAM_BIN}" >&2
  exit 2
fi
# Optional: the NFT module checks it is the bytecode deployed at NFT_PROGRAM_ID.
if [[ -n "${NFT_PROGRAM_BIN:-}" && ( ! -r "${NFT_PROGRAM_BIN}" || ! -s "${NFT_PROGRAM_BIN}" ) ]]; then
  printf 'NFT program binary is missing or unreadable: %s\n' "${NFT_PROGRAM_BIN}" >&2
  exit 2
fi

cleanup() {
  local status=$?
  set +e
  if [[ -n "${basecamp_pid}" ]] && kill -0 "${basecamp_pid}" 2>/dev/null; then
    kill "${basecamp_pid}" 2>/dev/null
    wait "${basecamp_pid}" 2>/dev/null
  fi
  if (( status != 0 )); then
    printf 'Basecamp E2E run retained for diagnosis: %s\n' "${run_root}" >&2
    if [[ -f "${run_root}/basecamp.log" ]]; then
      tail -120 "${run_root}/basecamp.log" >&2
    fi
  else
    printf 'Basecamp E2E run: %s\n' "${run_root}"
  fi
  exit "${status}"
}
trap cleanup EXIT

mkdir -p "${output_dir}" "${run_root}/user/modules" "${run_root}/user/plugins"

build_if_missing() {
  local override="$1"
  local output="$2"
  shift 2
  if [[ -n "${override}" ]]; then
    printf '%s\n' "${override}"
    return
  fi
  nix build "$@" -o "${output}"
  printf '%s\n' "${output}"
}

mcp_root="$(build_if_missing "${LOGOS_QT_MCP:-}" "${run_root}/result-mcp" .#test-framework)"
bundle_root="$(build_if_missing "${TOKEN_BASECAMP_BUNDLE:-}" "${run_root}/result-bundle" github:logos-co/logos-basecamp#bin-bundle-dir-inspector)"
wallet_install="$(build_if_missing "${TOKEN_WALLET_INSTALL:-}" "${run_root}/wallet-install" \
  'github:logos-blockchain/logos-execution-zone-module?rev=c4a403de2e8a9eb5b02e51890090b636740956d3#install-portable')"
token_install="$(build_if_missing "${TOKEN_MODULE_INSTALL:-}" "${run_root}/token-install" .#token-module-install-portable)"
nft_install="$(build_if_missing "${NFT_MODULE_INSTALL:-}" "${run_root}/nft-install" .#nft-module-install-portable)"
ui_install="$(build_if_missing "${TOKEN_UI_INSTALL:-}" "${run_root}/token-ui-install" .#token-ui-install-portable)"

cp -RL "${wallet_install}/modules/." "${run_root}/user/modules/"
cp -RL "${token_install}/modules/." "${run_root}/user/modules/"
cp -RL "${nft_install}/modules/." "${run_root}/user/modules/"
cp -RL "${ui_install}/plugins/." "${run_root}/user/plugins/"

basecamp_bin="${bundle_root}/bin/LogosBasecamp"
if [[ ! -x "${basecamp_bin}" ]]; then
  printf 'Basecamp binary unavailable: %s\n' "${basecamp_bin}" >&2
  exit 2
fi

QT_QPA_PLATFORM=offscreen \
QT_FORCE_STDERR_LOGGING=1 \
QML_DISABLE_DISK_CACHE=1 \
QML_INSPECTOR_PORT="${inspector_port}" \
LEE_WALLET_HOME_DIR="${wallet_home}" \
LD_LIBRARY_PATH="${bundle_root}/lib${LD_LIBRARY_PATH:+:${LD_LIBRARY_PATH}}" \
"${basecamp_bin}" --user-dir "${run_root}/user" -platform offscreen \
  >"${run_root}/basecamp.log" 2>&1 &
basecamp_pid=$!

inspector_ready=0
for _ in $(seq 1 120); do
  if (exec 3<>"/dev/tcp/127.0.0.1/${inspector_port}") 2>/dev/null; then
    exec 3>&- 3<&-
    inspector_ready=1
    break
  fi
  if ! kill -0 "${basecamp_pid}" 2>/dev/null; then
    printf 'Basecamp exited before inspector startup\n' >&2
    exit 1
  fi
  sleep 0.5
done

if (( inspector_ready != 1 )); then
  printf 'Inspector did not become ready on port %s\n' "${inspector_port}" >&2
  exit 1
fi

LOGOS_QT_MCP="${mcp_root}" \
QML_INSPECTOR_PORT="${inspector_port}" \
LEE_WALLET_HOME_DIR="${wallet_home}" \
TOKEN_E2E_OUTPUT="${output_dir}" \
node "${repo_root}/apps/token/tests/token-definition.mjs" "$@"
