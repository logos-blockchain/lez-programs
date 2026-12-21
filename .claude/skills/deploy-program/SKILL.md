---
description: Deploy a LEZ program to the sequencer. Use when the user asks to deploy, ship, or publish a program (e.g. "deploy the token program", "ship amm to the sequencer").
---

# deploy-program

Deploying a LEZ program is always a two-step process: build first, then deploy. Never deploy
without rebuilding first — a stale binary deploys silently but won't reflect recent code changes.

The program is one of the deployable programs `scripts/build-guests.sh` builds: `nft`, `token`,
`twap_oracle`, `token_mint_authority`, `ata`, `amm` and `stablecoin` (not `integration_tests`, a
test guest the packager can't build this way). If none is specified, list those and ask the user
to pick one.

## Steps

1. **Build** with `make build-programs PROGRAMS=<name>`. The binary is `target/guest/<name>.bin`.
2. **Deploy** with `spel deploy target/guest/<name>.bin --fee-payer <funded-account>`. It creates a
   fresh header account and the segment accounts, uploads the binary, and prints the header
   account id on stdout: that is the program id. Add `--no-save` to leave the program's
   `spel.toml` alone.
3. **Verify** with `spel program-info <program-id> --verify target/guest/<name>.bin` and report the
   program id to the user.

## Gotchas

- **Docker (with BuildKit) must be running** for the build. Fail fast if not.
- **The binary path follows a fixed convention** — derive it from the program name, don't guess.
- **Every deploy gets a new program id.** Everything derived from the old one is stale: client and
  config files, PDA-derived addresses (`cargo run -p <name>_program --example <name>_pdas` where one
  exists), and program-id inputs such as the AMM's `token_program_id`/`twap_oracle_program_id` and
  the ATA's `token_program_id`. Tell the user to update them.
- **The wallet needs `LEE_WALLET_HOME_DIR`** pointing at its config, and the fee payer must be funded.
- `docs/testnet-runbook.md` has the full deployment flow, including the manual
  `wallet program-loader deploy` alternative.
