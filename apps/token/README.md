# Token UI

A Basecamp-compatible QML UI module for creating and inspecting Token Program
and NFT Program assets through the `token_module` and `nft_module` core modules.

See the [Logos QML UI App Tutorial](https://github.com/logos-co/logos-tutorial/blob/master/tutorial-qml-ui-app.md) for more information.

The UI creates fresh public wallet accounts, submits fungible definitions
through `token_module` and NFTs through `nft_module`, and reads the connected
wallet's token and NFT accounts for the Inspect view. Raw `u128` values stay
decimal strings across the QML/C++ boundary.

## Token definitions

The Create view supports every current definition shape:

- Fungible definitions (Token Program): raw `u128` supply; fixed (`None`),
  self, or external mint authority. The Token Program stores no metadata.
- NFTs (NFT Program): name, printable supply and metadata (`Simple` or
  `Expanded` standard, URI and creators, up to 256 bytes each), stored on the
  definition. The master holding receives the print rights; a printable supply
  of N allows N − 1 prints. There is no input for decimals, symbol, image,
  royalties, collection, or mutable metadata.
- Target accounts: the definition and the initial holding (the master, for an
  NFT). Both must be fresh public wallet accounts, and both sign.

Before a wallet is connected, Inspect shows bundled example records so the
module remains useful as a visual shell. After connection it replaces those
records with live `walletDefinitions` results: the backend joins
`token_module.walletTokenAccounts` / `inspectDefinition` and
`nft_module.walletNftAccounts` / `inspectDefinition`. A module without a
configured program (`TOKEN_PROGRAM_ID`, `NFT_PROGRAM_ID`) contributes nothing;
one configured wrongly (`config_invalid`, such as a `*_PROGRAM_BIN` that isn't
the deployed bytecode) contributes nothing either, and Inspect says so. An
account can hold a Token and an NFT definition: each is its own row.
Display decimals shown for bundled examples are UI inference; the Token
Program does not store a decimal field.

The backend also exposes the remaining operations for future Inspect-tab
actions and Basecamp consumers: token `initializeHolding`, `transfer`, `burn`,
`mint` and authority changes, and NFT `initializeNftHolding`, `transferNft`,
`printNft` and `burnNft`. A transfer or print recipient must be an initialized
holding (`recipient_not_initialized`): initialize it first. A refusal in the
wallet's simulation comes back as `transaction_refused` with a `reason`, which
the Create view shows.

## Wallet / chain integration

This app is a `ui_qml` module with a hand-written C++ backend
(`src/TokenUiBackend.*`, run as the core module `token_ui_backend`) that depends on the
core **`lez_core`** wallet module, the **`token_module`** Token Program API
and the **`nft_module`** NFT Program API. The backend exposes an async QtRO surface
(`src/TokenUiBackend.rep`) plus an account list model to the QML view. Wallet
session behavior and the `Logos.Wallet` control come from
`apps/shared/wallet`.

**Onboarding is non-invasive.** The app opens straight to the first screen; the
navbar shows **Connect** or **Connected** + the account selector. **Connect**
adopts a shared wallet another app already opened, or opens an unencrypted
storage, without asking for a password. Only encrypted storage asks for its
password, in the **Unlock wallet** dialog. There is no path picking — the
wallet uses LEZ's canonical home, `~/.lee/wallet/` (override with
`LEE_WALLET_HOME_DIR`, the same var LEZ honors), and its config (`wallet_config.json`) self-initializes.

Account/keystore sharing follows the runtime:

- **Standalone** (`nix run .#token-ui`, Basecamp's standalone mode: its dev launcher
  hosting only this app): own core-module instance, but the canonical
  `~/.lee/wallet` keystore is shared with the LEZ wallet UI and any other LEZ
  app on the machine. A previously-created wallet auto-opens on launch.
- **Inside Basecamp**: the core wallet module is a single shared instance, so on
  startup `LogosWalletProvider` adopts the already-open wallet, surfacing
  **shared** accounts across apps.

## Setup

This project requires Nix with experimental features enabled. If you haven't already, enable them permanently:

```bash
mkdir -p ~/.config/nix && echo "experimental-features = nix-command flakes" >> ~/.config/nix/nix.conf
```

## Running the UI

From the repository root, start the packaged UI with:

```bash
TOKEN_PROGRAM_ID=<token header> NFT_PROGRAM_ID=<nft header> nix run .#token-ui
```

Each module needs its deployed program's header account, and reports
`config_missing` without it, or `config_invalid` when it is set but unusable.

This builds and runs the application in development mode.

## Updating Dependencies

To update the pinned versions of dependencies in `flake.lock`:

```bash
nix flake update
```
