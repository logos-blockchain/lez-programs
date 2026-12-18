---
description: Get the program ID (Image ID) for a LEZ program. Use when the user asks for a program's ID, image ID, or program address (e.g. "what's the token program id", "get the amm program id").
---

# program-id

A program has two ids; find out which one the user needs:

- **Program id (address)**: the header account the program was deployed to. Calls (`spel --program`),
  PDAs and config files use it. It comes from a deployment, not from the binary: `spel deploy` prints
  it, and `DEPLOYMENTS.md` records each network's. Every fresh deploy gets a new one.
- **ImageID**: the RISC Zero hash of the compiled guest. It identifies the code only.

The program is one of the deployable programs `scripts/build-guests.sh` builds: `nft`, `token`,
`twap_oracle`, `token_mint_authority`, `ata`, `amm` and `stablecoin` (not `integration_tests`, a
test guest the packager can't build this way). If none is specified, list those and ask the user
to pick one.

## Steps (ImageID)

1. **Check if the binary exists** at `target/guest/<name>.bin`.
2. **If missing, build it** with `make build-programs PROGRAMS=<name>`.
   - Docker (with BuildKit) must be running for this step. Fail fast if not.
3. **Print the ImageID** with `spel program-id target/guest/<name>.bin` and report it to the user.

To check that a deployed program runs this binary:
`spel program-info <program-id> --verify target/guest/<name>.bin`.
