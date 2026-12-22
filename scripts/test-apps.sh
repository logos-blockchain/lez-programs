#!/usr/bin/env bash
# Runs the app test suites: shared wallet C++ and QML, AMM C++ and QML, token C++ and QML,
# inside the flake's app-tests dev shell (Qt from its nixpkgs pin). The QML tests
# also need the Logos design system as QML from its source tree (its package is
# static libraries only). They run once against each design system below: set
# LOGOS_DESIGN_SYSTEM_QML to one or more directories holding Logos/Theme etc.,
# separated by colons, to use those instead of fetching.
#
# Usage: test-apps.sh [wallet|amm|token...] (default: all three)
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
build_dir="${APP_TEST_BUILD_DIR:-${repo_root}/target/app-tests}"
# Basecamp 0.4.0's (the oldest Basecamp the apps support) and a newer Basecamp master's.
design_system_revs="b632215a4d0574bbe98ce901d423709daf1de404 f202b707d68932ba82e35c88856ff328971296d8"

if [[ "${1:-}" != "--in-shell" ]]; then
  apps="${*:-wallet amm token}"
  for app in ${apps}; do
    case "${app}" in
      wallet | amm | token) ;;
      *) echo "Unknown app '${app}' (expected wallet, amm or token)" >&2; exit 1 ;;
    esac
  done
  if [[ " ${apps} " == *" wallet "* ]]; then
    LOGOS_WALLET_IDL_DECODER_LIBRARY="$(
      cd "${repo_root}"
      cargo build --locked -p wallet-idl-decoder --message-format=json-render-diagnostics |
        jq -er 'select(.reason == "compiler-artifact" and .target.name == "wallet_idl_decoder")
                | .filenames[] | select(endswith(".so") or endswith(".dylib"))'
    )"
    export LOGOS_WALLET_IDL_DECODER_LIBRARY
  fi
  design_system_qml="${LOGOS_DESIGN_SYSTEM_QML:-}"
  if [[ -z "${design_system_qml}" ]]; then
    for rev in ${design_system_revs}; do
      design_system_src="$(nix flake prefetch --json \
        "github:logos-co/logos-design-system/${rev}" \
        | sed -n 's/.*"storePath":"\([^"]*\)".*/\1/p')"
      echo "Design system ${rev}: ${design_system_src}/src/qml"
      design_system_qml="${design_system_qml:+${design_system_qml}:}${design_system_src}/src/qml"
    done
  fi
  exec nix develop "${repo_root}#app-tests" \
    -c env LOGOS_DESIGN_SYSTEM_QML="${design_system_qml}" "$0" --in-shell ${apps}
fi
shift
apps=" $* "

cd "${repo_root}"
qt_qml="$(dirname "$(dirname "$(command -v qmltestrunner)")")/lib/qt-6/qml"
wallet_qml="${build_dir}/wallet/qml"
# Checked here, not before `nix develop`: a /nix/store path the prefetch returns
# may exist only inside Nix (a private store mount).
IFS=: read -ra design_systems <<<"${LOGOS_DESIGN_SYSTEM_QML}"
for dir in "${design_systems[@]}"; do
  if [[ ! -f "${dir}/Logos/Theme/qmldir" ]]; then
    echo "No Logos design system QML in '${dir}'" >&2
    exit 1
  fi
done
export QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software QT_QUICK_CONTROLS_STYLE=Basic
use_design_system() {
  export QML_IMPORT_PATH="${wallet_qml}:$1:${qt_qml}"
  export QML2_IMPORT_PATH="${QML_IMPORT_PATH}"
}
use_design_system "${design_systems[0]}"

# The AMM and token QML tests import the wallet's built QML module.
if [[ "${apps}" == *" wallet "* || "${apps}" == *" amm "* || "${apps}" == *" token "* ]]; then
  cmake -S apps/shared/wallet -B "${build_dir}/wallet" -G Ninja \
    -DLOGOS_WALLET_BUILD_ACCESS=OFF -DLOGOS_WALLET_BUILD_QML=ON -DBUILD_TESTING=ON \
    -DLOGOS_WALLET_IDL_DECODER_LIBRARY="${LOGOS_WALLET_IDL_DECODER_LIBRARY:-}"
  cmake --build "${build_dir}/wallet"
fi
if [[ "${apps}" == *" amm "* ]]; then
  cmake -S apps/amm/tests/cpp -B "${build_dir}/amm" -G Ninja
  cmake --build "${build_dir}/amm"
fi
if [[ "${apps}" == *" token "* ]]; then
  cmake -S apps/token/tests/cpp -B "${build_dir}/token" -G Ninja
  cmake --build "${build_dir}/token"
fi

failed=0
run() {
  local name="$1"
  shift
  echo "=== ${name}"
  if ! "$@"; then
    echo "FAILED: ${name}"
    failed=1
  fi
}

# Run the wallet binaries directly: their ctest environment replaces the QML
# import path set above, which drops Qt Quick Controls.
if [[ "${apps}" == *" wallet "* ]]; then
  run "wallet C++" "${build_dir}/wallet/logos_wallet_access_test"
  run "wallet actor C++" "${build_dir}/wallet/logos_wallet_actor_test"
  run "wallet decoder C++" "${build_dir}/wallet/logos_wallet_idl_decoder_link_test"
  run "wallet portfolio and sequencer C++" ctest --test-dir "${build_dir}/wallet" --output-on-failure \
    -R '^logos_wallet_(portfolio_service|sequencer_.*)$'
fi
if [[ "${apps}" == *" amm "* ]]; then
  run "AMM C++" ctest --test-dir "${build_dir}/amm" --output-on-failure
fi
if [[ "${apps}" == *" token "* ]]; then
  run "token C++" ctest --test-dir "${build_dir}/token" --output-on-failure
fi
for dir in "${design_systems[@]}"; do
  use_design_system "${dir}"
  if [[ "${apps}" == *" wallet "* ]]; then
    run "wallet QML (${dir})" "${build_dir}/wallet/logos_wallet_qml_test"
    run "wallet AMM QML (${dir})" "${build_dir}/wallet/logos_wallet_amm_qml_test"
    run "wallet token QML (${dir})" "${build_dir}/wallet/logos_wallet_token_qml_test"
  fi
  if [[ "${apps}" == *" amm "* ]]; then
    run "AMM QML (${dir})" qmltestrunner -import "${qt_qml}" -import "${dir}" \
      -import "${wallet_qml}" -input apps/amm/tests/qml
  fi
  if [[ "${apps}" == *" token "* ]]; then
    run "token QML (${dir})" qmltestrunner -import "${qt_qml}" -import "${dir}" \
      -import "${wallet_qml}" -input apps/token/tests/qml
  fi
done

exit "${failed}"
