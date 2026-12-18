# AMM UI Validation

Validation for the New Position flow covers the shipped Rust client, QML
syntax, and the complete module build.

## Commands

`make test-apps` runs the wallet, AMM and token C++ and QML tests without
building the app, the QML tests once against Basecamp 0.4.0's design system and
once against a newer one (set `LOGOS_DESIGN_SYSTEM_QML` to design systems'
`src/qml` directories, separated by colons, to skip fetching them). The commands
below also cover the Rust client and the full module build.

Run from the repository root:

```bash
cargo +1.94.0 test -p amm_ffi
cargo +1.94.0 clippy -p amm_ffi --all-targets -- -D warnings
# The design system as QML from its source tree, at the revision Basecamp runs.
logos_qml=$(nix flake prefetch --json github:logos-co/logos-design-system/f202b707d68932ba82e35c88856ff328971296d8 | sed -n 's/.*"storePath":"\([^"]*\)".*/\1/p')/src/qml
amm_qml=$(nix build ./apps/amm#packages.x86_64-linux.default --no-link --print-out-paths)
qt_qml=$(nix-store --query --requisites "$amm_qml" | rg -m1 -- '-qtdeclarative-[0-9]')
qt_svg=$(nix-store --query --requisites "$amm_qml" | rg -m1 -- '-qtsvg-[0-9]')
export QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software QT_PLUGIN_PATH="$qt_svg/lib/qt-6/plugins"
amm_import="$amm_qml/lib"
test -f "$amm_import/Logos/Wallet/qmldir"
"$qt_qml/bin/qmltestrunner" -import "$qt_qml/lib/qt-6/qml" -import "$logos_qml" -import "$amm_import" -input apps/shared/wallet/tests/qml
"$qt_qml/bin/qmltestrunner" -import "$qt_qml/lib/qt-6/qml" -import "$logos_qml" -import "$amm_import" -input apps/amm/tests/qml
"$qt_qml/bin/qmllint" -I "$qt_qml/lib/qt-6/qml" -I "$logos_qml" -I "$amm_qml/lib" -I "$amm_import" apps/amm/qml/pages/LiquidityPage.qml apps/amm/qml/pages/PoolsPage.qml apps/amm/qml/components/liquidity/NewPositionForm.qml apps/amm/qml/components/liquidity/LiquidityConfirmationSummary.qml
```

When shared AMM program types or instruction signatures change, also run the
affected Rust checks:

```bash
RISC0_DEV_MODE=1 cargo +1.94.0 test -p amm_program
cargo +1.94.0 build -p idl-gen --release
./target/release/idl-gen programs/amm/core --message Message --state AmmState --events event > /tmp/amm-idl.json
diff artifacts/amm-idl.json /tmp/amm-idl.json
```

Live wallet/sequencer validation uses the configured Network and an External
Wallet Provider. Open the AMM UI, select two TokenProgram-scoped fungible token
definitions, preview an active or missing Pool, submit, and verify the returned
transaction ID is displayed.

## Acceptance Checklist

- Context exposes Wallet-Scoped Holdings and configured token definitions.
- No fee selection in the form — the swap fee is instance-wide (set at
  `initialize`, stored in the AMM config) and applies to every pool.
- Missing pool flow accepts an editable `X Token A = Y Token B` ratio and
  scales either deposit from the minimum that mints more than
  `MINIMUM_LIQUIDITY`.
- Active Pool flow keeps the reserve ratio and previews expected LP output.
- Create and add plans encode the IDL's `NewDefinition` and `AddLiquidity`
  messages and select the config and pool actors, respectively, as the root mention.
- Submit re-quotes and surfaces `quote_changed` when the request no longer
  matches the preview hash.
