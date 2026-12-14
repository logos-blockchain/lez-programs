#!/usr/bin/env bash
# Runs the app test suites: shared wallet C++ and QML, AMM C++ and QML, token C++ and QML,
# inside the flake's app-tests dev shell (Qt from its nixpkgs pin). The AMM QML
# tests also need the Logos design system: set LOGOS_DESIGN_SYSTEM to a built
# package to skip building it.
#
# Usage: test-apps.sh [wallet|amm|token...] (default: all three)
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
build_dir="${APP_TEST_BUILD_DIR:-${repo_root}/target/app-tests}"
design_system_rev="6176f0d7a5dfeb64a7f0f98e7ca2bf71a4804772"

if [[ "${1:-}" != "--in-shell" ]]; then
  apps="${*:-wallet amm token}"
  for app in ${apps}; do
    case "${app}" in
      wallet | amm | token) ;;
      *) echo "Unknown app '${app}' (expected wallet, amm or token)" >&2; exit 1 ;;
    esac
  done
  design_system="${LOGOS_DESIGN_SYSTEM:-}"
  if [[ -z "${design_system}" && " ${apps} " == *" amm "* ]]; then
    design_system="$(nix build --no-link --print-out-paths \
      "github:logos-co/logos-design-system/${design_system_rev}")"
  fi
  exec nix develop "${repo_root}#app-tests" \
    -c env LOGOS_DESIGN_SYSTEM="${design_system}" "$0" --in-shell ${apps}
fi
shift
apps=" $* "

cd "${repo_root}"
qt_qml="$(dirname "$(dirname "$(command -v qmltestrunner)")")/lib/qt-6/qml"
wallet_qml="${build_dir}/wallet/qml"
export QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software QT_QUICK_CONTROLS_STYLE=Basic
export QML_IMPORT_PATH="${wallet_qml}:${qt_qml}" QML2_IMPORT_PATH="${wallet_qml}:${qt_qml}"

# The AMM QML tests import the wallet's built QML module.
if [[ "${apps}" == *" wallet "* || "${apps}" == *" amm "* ]]; then
  cmake -S apps/shared/wallet -B "${build_dir}/wallet" -G Ninja \
    -DLOGOS_WALLET_BUILD_ACCESS=OFF -DLOGOS_WALLET_BUILD_QML=ON -DBUILD_TESTING=ON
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
  run "wallet QML" "${build_dir}/wallet/logos_wallet_qml_test"
  run "wallet AMM QML" "${build_dir}/wallet/logos_wallet_amm_qml_test"
  run "wallet token QML" "${build_dir}/wallet/logos_wallet_token_qml_test"
fi
if [[ "${apps}" == *" amm "* ]]; then
  run "AMM C++" ctest --test-dir "${build_dir}/amm" --output-on-failure
  run "AMM QML" qmltestrunner -import "${qt_qml}" -import "${LOGOS_DESIGN_SYSTEM}/lib" \
    -import "${wallet_qml}" -input apps/amm/tests/qml
fi
if [[ "${apps}" == *" token "* ]]; then
  run "token C++" ctest --test-dir "${build_dir}/token" --output-on-failure
  run "token QML" qmltestrunner -import "${qt_qml}" -input apps/token/tests/qml
fi

exit "${failed}"
