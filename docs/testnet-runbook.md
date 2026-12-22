# Testnet runbook (LEZ v0.4.1)

End-to-end steps to deploy the programs, create tokens, run an AMM pool with its TWAP oracle,
claim from the faucet and bootstrap the stablecoin, using `spel` and `wallet`, in the order
they must happen. Each step's commands set the shell variables the later steps use, so run
them in one shell, top to bottom.

> **LEZ version.** This runbook targets **LEZ v0.4.1**, the actor model: a transaction
> sends one message to a **root** actor and declares every other actor the message reaches.
> For the v0.2.5 instruction-based programs, use this runbook from git history
> (`git log -- docs/testnet-runbook.md`); the `testnet-legacy` deployment in
> [DEPLOYMENTS.md](../DEPLOYMENTS.md) keeps its own copy on the
> `docs/testnet-legacy-deployment` branch.

> **Golden rule:** a program's id is the **header account** it was deployed to, and
> **every PDA is derived from that id** (config, pool, vaults, LP definition, LP lock,
> current tick, the faucet's mint authority, the stablecoin's engine, …). Every deploy goes
> to a fresh header, so a redeploy is a new, empty program with new PDAs: recompute them and
> redo its setup. Treat program ids and PDAs as deployment-specific; never reuse old values.

The [token guide](token/README.md) and the [NFT guide](nft/README.md) cover those programs'
messages in depth; this runbook uses what the AMM, the oracle and the stablecoin need.

---

## Contents

- [0. Prerequisites](#0-prerequisites)
  - [Argument formats](#argument-formats)
  - [Sending a message](#sending-a-message)
- [1. Build & deploy the programs](#1-build--deploy-the-programs)
- [2. Wallet CLI basics](#2-wallet-cli-basics)
- [3. Create two tokens](#3-create-two-tokens)
  - [(Optional) Transfer tokens](#optional-transfer-tokens)
- [4. Derive the AMM PDAs](#4-derive-the-amm-pdas)
  - [All PDA helpers](#all-pda-helpers)
- [5. Initialize the AMM](#5-initialize-the-amm)
- [6. Create a pool](#6-create-a-pool)
- [7. Verify](#7-verify)
- [8. Swap](#8-swap)
- [9. Add and remove liquidity](#9-add-and-remove-liquidity)
- [10. Open a TWAP window](#10-open-a-twap-window)
- [11. Record a tick](#11-record-a-tick)
- [12. Publish a price](#12-publish-a-price)
- [13. (Admin) Withdraw protocol fees, rotate the authority](#13-admin-withdraw-protocol-fees-rotate-the-authority)
- [14. Faucet: claim tokens](#14-faucet-claim-tokens)
- [15. Stablecoin](#15-stablecoin)
  - [15.1 Collateral and derivation](#151-collateral-and-derivation)
  - [15.2 (Alternative) A key-owned oracle](#152-alternative-a-key-owned-oracle)
  - [15.3 Initialize](#153-initialize)
  - [15.4 Verify](#154-verify)
  - [15.5 Open the market](#155-open-the-market)
- [Gotchas](#gotchas)

---

## 0. Prerequisites

- **Docker running** (guest builds cross-compile through it).
- **`spel`** v0.8.1, the tag the workspace pins (`spel-attrs` in the root `Cargo.toml`),
  and LEZ's **`wallet`** at v0.4.1, on `PATH`. Clients built against an earlier LEZ can't
  send to a v0.4.1 chain: every signature covers the chain's zone.
  ```bash
  cargo +1.98.1 install --locked --git https://github.com/logos-co/spel.git \
    --tag v0.8.1 spel
  ```
- **`jq`**, and **`cargo`** for the PDA helpers.
- **Wallet home** exported in every shell, so `wallet` and `spel` use the same wallet and
  network. The wallet reads its password from `LEE_WALLET_PASSWORD`, or prompts on a TTY
  (piped stdin does not work):
  ```bash
  export LEE_WALLET_HOME_DIR="$HOME/.lee/wallet"
  export LEE_WALLET_PASSWORD='<your wallet password>'
  ```
- The wallet configured to reach your sequencer, in
  `$LEE_WALLET_HOME_DIR/wallet_config.json` (one `sequencer` object):
  ```json
  {
    "sequencer": { "sequencer_addr": "http://127.0.0.1:3040" },
    "seq_poll_timeout": "3s",
    "seq_tx_poll_max_blocks": 40,
    "seq_poll_max_retries": 5,
    "seq_block_poll_max_amount": 100
  }
  ```
  Use a dedicated wallet home per network: synced state from one sequencer does not carry
  over to another.

  The wallet waits for each transaction for `seq_poll_timeout` × `seq_poll_max_retries`.
  That suits a local sequencer's 15 s blocks, but testnet's blocks are 30 s to 4 min apart,
  and a wallet that stops waiting aborts a multi-transaction deploy halfway (`Transaction not
  found in preconfigured amount of blocks`), leaving its segment accounts unusable. For
  testnet, wait about 10 minutes:
  ```json
  "seq_poll_timeout": "12s",
  "seq_tx_poll_max_blocks": 20,
  "seq_poll_max_retries": 50,
  ```
- A **funded public account** to pay fees. Every transaction is charged, and fresh accounts
  hold nothing to pay with:
  ```bash
  PAYER=<funded account's base58 id>
  wallet account get -a "Public/$PAYER"   # Balance <n>, nonce <n>
  ```
- The **IDLs** in `artifacts/` (regenerate with `make idl`). Run every command from the
  repository root.

### Argument formats

| Kind | Accepted forms |
|---|---|
| **account** (`--root`, `--actor`, `--signer`, `--fee-payer`, account fields) | a wallet label, base58, or `0x`-prefixed hex |
| **actor** (`--root`, `--actor`) | `<account>@<program>`; a bare account is that account under `--program` |
| **program id** | the base58 id of the program's **header account** (step 1). `spel --program` rejects a binary path. |
| **wallet account** (`wallet … -a`, `wallet program-loader … --header/--segments/--payer`) | a label, or `Public/<base58>`. A bare id is taken as a label. |
| **amount** (`u128`) | a decimal integer in base units. `1000000000000000000` is one whole token at 18 decimals. |
| **`Option<account>`** (`--mint-authority`, …) | an account for `Some`, or `none` |

`spel --idl <IDL> -- <message> --help` lists a message's fields.

### Sending a message

Every state change below is one `spel … send`:

```text
spel --idl <IDL> --program <PROGRAM_ID> --fee-payer "$PAYER" send \
  --root <ACTOR> [--signer <ACCOUNT>]... [--no-auto-actors] [--actor <ACTOR>]... \
  -- <message> [--field value]...
```

- **`--root`** is the actor the transaction's message goes to.
- **`--actor`** declares another actor the message reaches. LEZ loads only declared actors:
  a message to an undeclared one fails the transaction, and so does a token credit to an
  undeclared public holding. Declaring an actor that isn't reached is harmless. The token
  steps let spel declare the actors named in the message's account fields; the other steps
  list the full set and pass `--no-auto-actors`, so spel adds nothing of its own.
- **`--signer`** signs with that account's key. The signature authorizes every declared
  actor on that account, and only on the root call: a handler passes authority on only as
  explicit grants.
- **Exit status:** `0` means a declared actor changed. `2` means simulation refused the call
  (`Refused in simulation, so not sent: <reason>`; nothing is sent and no fee is charged) or
  the included transaction changed nothing. `1` is an error. Check it, and verify state with
  `spel inspect`.
- **A declared clock makes every send exit `0`.** The clock changes every block, so a
  message that declares it and then does nothing (a `record-tick` within its sampling
  interval, a `publish-price` without two observations, steps 11–12) still exits `0`, and
  its fee is charged. For those, check the actor you meant to change.

The LEZ clock is a system actor that many steps declare. Its account is fixed; its program id
changes between LEZ versions, so read it from the chain:

```bash
CLOCK=4BdcjoXkq786TMWcBGGHqcxeLYMZmn17rL4eM9ZyRWNT
CLOCK_ACTOR="$CLOCK@$(spel inspect "$CLOCK" | jq -r 'keys[0]')"
```

---

## 1. Build & deploy the programs

**Skip this if you use an existing deployment**; you only need its program ids.

```bash
make build-programs        # every guest → target/guest/<program>.bin
```

`spel deploy` creates a fresh header account and the segment accounts a binary needs in the
wallet, uploads it through LEZ's `program_loader`, and prints the program id (the header
account) on stdout. The new accounts hold nothing, so `--fee-payer` pays. A deploy is one
transaction per 96 KiB segment plus the header's, so each takes a few minutes on testnet:

```bash
TOKEN=$(spel deploy target/guest/token.bin --fee-payer "$PAYER" --no-save)
AMM=$(spel deploy target/guest/amm.bin --fee-payer "$PAYER" --no-save)
TWAP=$(spel deploy target/guest/twap_oracle.bin --fee-payer "$PAYER" --no-save)
FAUCET=$(spel deploy target/guest/token_mint_authority.bin --fee-payer "$PAYER" --no-save)
STABLECOIN=$(spel deploy target/guest/stablecoin.bin --fee-payer "$PAYER" --no-save)
NFT=$(spel deploy target/guest/nft.bin --fee-payer "$PAYER" --no-save)
ATA=$(spel deploy target/guest/ata.bin --fee-payer "$PAYER" --no-save)
```

The later steps use the first five; NFT and ATA complete the deployment (their guides and
the ATA's PDA helper take these ids). Label each header in the wallet, since nothing else
records which account is which program, and check that the chain holds the code you built:

```bash
wallet account label -a "Public/$TOKEN" --label token-program
spel program-info "$TOKEN" --verify target/guest/token.bin   # ImageID, segments, verify ✅
```

- `--no-save` leaves the programs' `spel.toml` files alone.
- `--immutable` deploys a program that can never be upgraded.
- Keep the header keys in the wallet: they upgrade a mutable program, and the stablecoin's
  header signs its `Initialize` (§15). Back up the wallet's `storage.json` after deploying.
- [DEPLOYMENTS.md](../DEPLOYMENTS.md) records each network's program ids, segments and
  deployment cost.
- `wallet program-loader deploy --elf <bin> --header <acct> --segments <acct>... --payer <acct>`
  does the same with accounts you create yourself. The segment count must match exactly;
  `--dry-run` with too many names the right count before uploading anything.
  `apps/amm/tests/testnet/setup-amm-testnet.sh` scripts that flow.

To use an existing deployment, set the same variables to its program ids instead.
(`spel program-id <bin>` prints a binary's ImageID, which identifies the code but is not an
address.)

## 2. Wallet CLI basics

The `wallet` CLI holds the keys `spel` signs with. Create a **public** account with a
`--label` you can recognize later, list the accounts, and read an account's id:

```bash
wallet account new public --label example
wallet account list                       # each account's path, Public/<id> and [label]
wallet account id --account-id example    # the bare base58 id
```

This runbook keeps ids in shell variables with a small helper:

```bash
id() { wallet account id --account-id "$1"; }
```

## 3. Create two tokens

You need **two different** fungible tokens. A token's definition and its first holding are
two fresh accounts, and both sign the creation:

```bash
for label in token-a-def token-a-holding token-b-def token-b-holding; do
  wallet account new public --label "$label"
done
DEF_A=$(id token-a-def); HOLDING_A=$(id token-a-holding)
DEF_B=$(id token-b-def); HOLDING_B=$(id token-b-holding)
```

A token's `mint_authority` decides who can mint more after the initial supply. Here it is the
faucet's mint authority (§14), so anyone can top up later; `none` fixes the supply, and an
account you control makes you the minter. The faucet's PDA derives from both program ids:

```bash
FAUCET_AUTHORITY=$(cargo run -q -p token_mint_authority_program --example mint_authority -- \
  "$FAUCET" "$TOKEN" | awk '$1=="base58:" {print $2}')
```

The definition's token actor is the root; it creates the definition and mints the supply to
the holding:

```bash
spel --idl artifacts/token-idl.json --program "$TOKEN" --fee-payer "$PAYER" send \
  --root "$DEF_A" --signer "$DEF_A" --signer "$HOLDING_A" \
  -- new-definition --name "Token A" --total-supply 1000000000000000000000 \
  --mint-authority "$FAUCET_AUTHORITY" --holding "$HOLDING_A"

spel --idl artifacts/token-idl.json --program "$TOKEN" --fee-payer "$PAYER" send \
  --root "$DEF_B" --signer "$DEF_B" --signer "$HOLDING_B" \
  -- new-definition --name "Token B" --total-supply 1000000000000000000000 \
  --mint-authority "$FAUCET_AUTHORITY" --holding "$HOLDING_B"
```

Inspect a definition or a holding (state lives on the account, under the program):

```bash
spel --idl artifacts/token-idl.json --program "$TOKEN" inspect "$DEF_A@$TOKEN"      # Definition
spel --idl artifacts/token-idl.json --program "$TOKEN" inspect "$HOLDING_A@$TOKEN"  # Holding
```

### (Optional) Transfer tokens

The recipient needs a holding of the same token first. Its account signs its initialization:

```bash
wallet account new public --label token-a-recipient
RECIPIENT_A=$(id token-a-recipient)
spel --idl artifacts/token-idl.json --program "$TOKEN" --fee-payer "$PAYER" send \
  --root "$RECIPIENT_A" --signer "$RECIPIENT_A" -- initialize-holding --definition "$DEF_A"
```

The sender's holding is the root and signs; spel declares the recipient's holding from the
`to` field:

```bash
spel --idl artifacts/token-idl.json --program "$TOKEN" --fee-payer "$PAYER" send \
  --root "$HOLDING_A" --signer "$HOLDING_A" \
  -- transfer --to "$RECIPIENT_A" --amount 1000000000000000000
spel --idl artifacts/token-idl.json --program "$TOKEN" inspect "$RECIPIENT_A@$TOKEN"
```

A recipient that holds another token refuses the credit (`recipient holds another token`), and
the whole transfer fails. The [token guide](token/README.md) covers minting, burning and the
mint authority.

## 4. Derive the AMM PDAs

Program PDAs use each program's own **SHA-256 seed scheme**, which `spel pda` does not
compute. Each program ships an `examples/*_pdas` helper that derives its PDAs with its own
core crate, so they match the guest.

An AMM instance is namespaced by `(owner, nonce)`: the `<OWNER>` that signs `initialize` in
step 5, and a 32-byte nonce. The helper derives the default instance (all-zero nonce). Pick
the owner now:

```bash
wallet account new public --label amm-owner
OWNER=$(id amm-owner)

PDAS=$(cargo run -q -p amm_program --example amm_pdas -- "$AMM" "$OWNER" "$TWAP" "$DEF_A" "$DEF_B")
echo "$PDAS"
pda() { awk -v k="$1" '$1==k {print $2}' <<<"$PDAS"; }
CONFIG=$(pda config); POOL=$(pda pool); VAULT_A=$(pda vault_a); VAULT_B=$(pda vault_b)
LP_DEF=$(pda pool_definition_lp); LP_LOCK=$(pda lp_lock_holding); TICK=$(pda current_tick_account)
FEE_A=$(pda protocol_fee_a); FEE_B=$(pda protocol_fee_b)
```

The pool's address doesn't depend on the order of the two definitions, but `vault_a` and
`protocol_fee_a` belong to the first one you pass. Pass them in the order you create the pool
with (step 6), where they become the pool's token A and token B.

### All PDA helpers

| program | command | prints |
|---|---|---|
| amm | `cargo run -q -p amm_program --example amm_pdas -- <amm> <owner> [<twap> <def_a> <def_b>]` | config; + pool, vault_a/b, pool_definition_lp, lp_lock_holding, current_tick_account, protocol_fee_a/b |
| twap_oracle | `cargo run -q -p twap_oracle_program --example twap_oracle_pdas -- <twap> <price_source> <source_program \| key> [<window>]` | current_tick_account; + price_observations, oracle_price_account (with a window) |
| ata | `cargo run -q -p ata_program --example ata_pdas -- <ata> <asset> <owner> <definition>` | the ATA address |
| token_mint_authority | `cargo run -q -p token_mint_authority_program --example mint_authority -- <faucet> <token>` | the faucet's mint authority, as `base58:` and `hex:` lines |
| token_mint_authority | `cargo run -q -p token_mint_authority_program --example faucet_allowance -- <faucet> <token> <claimant> <definition>` | the claimant's allowance, as `base58:` and `hex:` lines |
| stablecoin | `cargo run -q -p stablecoin_program --example stablecoin_pdas -- <stablecoin> [<owner>]` | engine, stablecoin_definition, surplus_holding; + that owner's position_vault |

(The token program has no PDAs.)

## 5. Initialize the AMM

The owner's own AMM actor is the root and signs; it creates the namespace's config actor. The
config carries the instance's program ids, its admin `authority` (who may later withdraw
protocol fees or hand the role on, step 13), the instance-wide `swap_fee_bps` (below 10000 =
100%) and `protocol_fee_bps` (the share *of the swap fee* diverted to the protocol, in bps of
the fee; `0` = none, up to `10000`). Both fees are set **once here** and apply to every pool
in the namespace:

```bash
AUTHORITY=$OWNER
NONCE=0000000000000000000000000000000000000000000000000000000000000000
AMM_CONFIG=$(jq -cn --arg token "$TOKEN" --arg twap "$TWAP" --arg authority "$AUTHORITY" \
  '{token_program_id: $token, twap_oracle_program_id: $twap, authority: $authority,
    swap_fee_bps: 30, protocol_fee_bps: 2000}')

spel --idl artifacts/amm-idl.json --program "$AMM" --fee-payer "$PAYER" send \
  --root "$OWNER" --signer "$OWNER" --no-auto-actors --actor "$CONFIG@$AMM" \
  -- initialize --nonce "$NONCE" --config "$AMM_CONFIG"
```

> A second `initialize` for the same `(owner, nonce)` is refused (`AMM config already
> exists`). The authority may be another account; it need not sign here.

## 6. Create a pool

The config actor is the root. Three holdings sign: yours of token A and of token B (debited
by the deposit), and a **fresh** account for the LP tokens, whose LP holding the token program
initializes in the same call:

```bash
wallet account new public --label amm-lp
HOLDING_LP=$(id amm-lp)

spel --idl artifacts/amm-idl.json --program "$AMM" --fee-payer "$PAYER" send \
  --root "$CONFIG@$AMM" --signer "$HOLDING_A" --signer "$HOLDING_B" --signer "$HOLDING_LP" \
  --no-auto-actors --actor "$POOL@$AMM" \
  --actor "$HOLDING_A@$TOKEN" --actor "$HOLDING_B@$TOKEN" --actor "$HOLDING_LP@$TOKEN" \
  --actor "$DEF_A@$TOKEN" --actor "$DEF_B@$TOKEN" --actor "$VAULT_A@$TOKEN" --actor "$VAULT_B@$TOKEN" \
  --actor "$FEE_A@$TOKEN" --actor "$FEE_B@$TOKEN" --actor "$LP_DEF@$TOKEN" --actor "$LP_LOCK@$TOKEN" \
  --actor "$TICK@$TWAP" --actor "$CLOCK_ACTOR" \
  -- new-definition --config "$CONFIG" \
  --definition-token-a-id "$DEF_A" --definition-token-b-id "$DEF_B" \
  --user-holding-a "$HOLDING_A" --user-holding-b "$HOLDING_B" --user-holding-lp "$HOLDING_LP" \
  --token-a-amount 100000000000000000000 --token-b-amount 100000000000000000000 \
  --deadline 18446744073709551615
```

- Amounts must satisfy `isqrt(token_a_amount × token_b_amount) > 1000` (`MINIMUM_LIQUIDITY`);
  that much LP is locked forever in `lp_lock_holding`, and the LP holding gets the rest.
- `deadline` is a ms timestamp; `18446744073709551615` (`u64::MAX`) never expires.
- The pool also creates its oracle **current-tick** actor, at the pool's opening price.
- Re-creating a pool for the same pair under the same config is refused
  (`pool already exists`), and a used `user_holding_lp` is bound to its pool's LP token.

## 7. Verify

```bash
spel --idl artifacts/amm-idl.json --program "$AMM" inspect "$POOL@$AMM"   # Pool: reserves, LP supply
spel --idl artifacts/token-idl.json --program "$TOKEN" inspect "$HOLDING_LP@$TOKEN"
```

`reserve_a`/`reserve_b` equal the deposits, and the vaults hold them.

## 8. Swap

The pool is the root. The input holding signs (it is debited); the output holding must
already hold the output token. `--token-in` names the input token, and
`--protocol-fee-holding`'s actor is that token's protocol-fee PDA:

```bash
SWAP_ACTORS=(--no-auto-actors --actor "$HOLDING_A@$TOKEN" --actor "$HOLDING_B@$TOKEN"
  --actor "$VAULT_A@$TOKEN" --actor "$VAULT_B@$TOKEN" --actor "$TICK@$TWAP" --actor "$CLOCK_ACTOR")

# A → B: spend exactly 1 A, accept any nonzero B.
spel --idl artifacts/amm-idl.json --program "$AMM" --fee-payer "$PAYER" send \
  --root "$POOL@$AMM" --signer "$HOLDING_A" "${SWAP_ACTORS[@]}" --actor "$FEE_A@$TOKEN" \
  -- swap-exact-input --token-in "$DEF_A" --user-input-holding "$HOLDING_A" \
  --user-output-holding "$HOLDING_B" --swap-amount-in 1000000000000000000 --min-amount-out 1 \
  --deadline 18446744073709551615

# B → A: receive exactly 0.5 A, spend at most 1 B.
spel --idl artifacts/amm-idl.json --program "$AMM" --fee-payer "$PAYER" send \
  --root "$POOL@$AMM" --signer "$HOLDING_B" "${SWAP_ACTORS[@]}" --actor "$FEE_B@$TOKEN" \
  -- swap-exact-output --token-in "$DEF_B" --user-input-holding "$HOLDING_B" \
  --user-output-holding "$HOLDING_A" --exact-amount-out 500000000000000000 \
  --max-amount-in 1000000000000000000 --deadline 18446744073709551615
```

- **Slippage:** `--min-amount-out` (exact input) and `--max-amount-in` (exact output) bound
  the price; a swap past them is refused in simulation (`output below minimum`).
- **Fees:** the swap fee stays in the pool. `protocol_fee_bps` of it goes to the input
  token's protocol-fee PDA, which the swap creates on first use (step 13 withdraws it).
- The swap also moves the pool's current tick, which feeds the TWAP oracle (steps 10–12).

Verify: the input reserve grew by the input, the output reserve shrank by the output, and the
vaults hold the reserves:

```bash
spel --idl artifacts/amm-idl.json --program "$AMM" inspect "$POOL@$AMM" | jq '.Pool | {reserve_a, reserve_b}'
```

## 9. Add and remove liquidity

The pool is the root. Adding takes up to the two maximums at the pool's ratio and mints LP
pro rata; both token holdings sign. The LP holding already exists, so it need not sign:

```bash
LIQUIDITY_ACTORS=(--no-auto-actors --actor "$HOLDING_A@$TOKEN" --actor "$HOLDING_B@$TOKEN"
  --actor "$HOLDING_LP@$TOKEN" --actor "$VAULT_A@$TOKEN" --actor "$VAULT_B@$TOKEN"
  --actor "$LP_DEF@$TOKEN" --actor "$TICK@$TWAP" --actor "$CLOCK_ACTOR")

spel --idl artifacts/amm-idl.json --program "$AMM" --fee-payer "$PAYER" send \
  --root "$POOL@$AMM" --signer "$HOLDING_A" --signer "$HOLDING_B" "${LIQUIDITY_ACTORS[@]}" \
  -- add-liquidity --user-holding-a "$HOLDING_A" --user-holding-b "$HOLDING_B" \
  --user-holding-lp "$HOLDING_LP" --min-amount-liquidity 1 \
  --max-amount-to-add-token-a 10000000000000000000 --max-amount-to-add-token-b 10000000000000000000 \
  --deadline 18446744073709551615
```

Removing burns LP from the LP holding, which signs, and pays both tokens out at the pool's
ratio:

```bash
LP_BALANCE=$(spel --idl artifacts/token-idl.json --program "$TOKEN" inspect "$HOLDING_LP@$TOKEN" \
  | jq -r .Holding.balance)

spel --idl artifacts/amm-idl.json --program "$AMM" --fee-payer "$PAYER" send \
  --root "$POOL@$AMM" --signer "$HOLDING_LP" "${LIQUIDITY_ACTORS[@]}" \
  -- remove-liquidity --user-holding-a "$HOLDING_A" --user-holding-b "$HOLDING_B" \
  --user-holding-lp "$HOLDING_LP" --remove-liquidity-amount "$(python3 -c "print($LP_BALANCE // 2)")" \
  --min-amount-to-remove-token-a 1 --min-amount-to-remove-token-b 1 --deadline 18446744073709551615
```

> Amounts are `u128`, so compute them with `python3` (or `bc`), not `$((…))`: shell
> arithmetic is 64-bit, and this LP balance (about `1e20`) already overflows it.

## 10. Open a TWAP window

The TWAP oracle keeps, per pool and window, an **observations** ring buffer and a **price**
account. The pool opens both; it is the root, no one signs, and the price starts at the
pool's current tick. `window_duration` is in **milliseconds** and seeds both PDAs, so each
window has its own pair:

```bash
WINDOW=172800000   # 48 h: publishable on testnet's blocks (see the note below)
ORACLE_PDAS=$(cargo run -q -p twap_oracle_program --example twap_oracle_pdas -- \
  "$TWAP" "$POOL" "$AMM" "$WINDOW")
echo "$ORACLE_PDAS"   # current_tick_account (= $TICK), price_observations, oracle_price_account
OBSERVATIONS=$(awk '$1=="price_observations" {print $2}' <<<"$ORACLE_PDAS")
PRICE=$(awk '$1=="oracle_price_account" {print $2}' <<<"$ORACLE_PDAS")

spel --idl artifacts/amm-idl.json --program "$AMM" --fee-payer "$PAYER" send \
  --root "$POOL@$AMM" --no-auto-actors --actor "$TICK@$TWAP" --actor "$CLOCK_ACTOR" \
  --actor "$OBSERVATIONS@$TWAP" --actor "$PRICE@$TWAP" \
  -- create-price-accounts --window-duration "$WINDOW"
```

> **Pick the window from the chain's block gaps.** The oracle samples every `window / 2048`,
> and `publish-price` (step 12) refuses when the newest sample is older than four intervals.
> A tick can only be recorded in a block before the publish, so four intervals,
> `window / 512`, must exceed the longest gap between two blocks, or the price can never be
> published:
>
> | Chain | Block gaps | Window | Sampling interval | Publish tolerance |
> |---|---|---|---|---|
> | local sequencer | 15 s | ≥ ~2 h, e.g. `16384000` (4.5 h) | 8 s | 32 s |
> | testnet | 30 s – 4 min (median 1 min) | `172800000` (48 h) | 84 s | 5.6 min |
>
> A window can't change later: it seeds the observations and price accounts.

The price account quotes token B per token A, as Q64.64 (`2^64` = 1.0):

```bash
spel --idl artifacts/twap_oracle-idl.json --program "$TWAP" inspect "$PRICE@$TWAP"
```

## 11. Record a tick

`record-tick` appends the current tick to the window's observations, when a sampling
interval (`window / 2048`) has passed since the last one. It goes **straight to the
oracle**: the current-tick actor is the root, and anyone may send it.

`create-price-accounts` stored the first observation, so wait one sampling interval first.
Sooner, nothing is appended, yet the send still exits `0` (the clock changed), so check that
`total_entries` grew:

```bash
sleep $(( WINDOW / 2048 / 1000 + 5 ))   # one sampling interval, plus a margin
spel --idl artifacts/twap_oracle-idl.json --program "$TWAP" --fee-payer "$PAYER" send \
  --root "$TICK@$TWAP" --no-auto-actors --actor "$CLOCK_ACTOR" --actor "$OBSERVATIONS@$TWAP" \
  -- record-tick --window-duration "$WINDOW"
spel --idl artifacts/twap_oracle-idl.json --program "$TWAP" inspect "$OBSERVATIONS@$TWAP" \
  | jq '.PriceObservations.total_entries'   # 2 after the first record
```

If more than a window passed since step 10, the first record replaces the first observation
instead, `total_entries` stays 1, and a price needs one more record: a single tick held over
that gap would outweigh every later sample.

`--window-duration` must match step 10: it picks the observations actor. Nothing records
ticks on its own: a keeper sends it regularly, and swaps (step 8) move the tick in between.

## 12. Publish a price

`publish-price` computes the window's TWAP from the observations, extended to *now* at the
current tick, and writes it to the price account. Same root, permissionless, re-runnable:

```bash
spel --idl artifacts/twap_oracle-idl.json --program "$TWAP" --fee-payer "$PAYER" send \
  --root "$TICK@$TWAP" --no-auto-actors --actor "$CLOCK_ACTOR" --actor "$OBSERVATIONS@$TWAP" \
  --actor "$PRICE@$TWAP" -- publish-price --window-duration "$WINDOW"
spel --idl artifacts/twap_oracle-idl.json --program "$TWAP" inspect "$PRICE@$TWAP" | jq '.Price | {price, timestamp}'
```

- With fewer than two observations there is no average yet: nothing is published, and the
  send still exits `0`. Check that the price's `timestamp` moved.
- Refused with `observations are stale; call RecordTick before publishing` when the newest
  observation is more than four sampling intervals old: record a tick (step 11) first, in an
  earlier block.
- Until the ring buffer has filled once, the average runs from the window's first
  observation, which can be shorter or longer than the window.

---

## 13. (Admin) Withdraw protocol fees, rotate the authority

With `protocol_fee_bps > 0` (step 5), each swap diverts that share of its fee, in the
**input** token, into the per-`(config, token)` protocol-fee PDA (`protocol_fee_a` /
`protocol_fee_b`, step 4). It is an ordinary token holding:

```bash
spel --idl artifacts/token-idl.json --program "$TOKEN" inspect "$FEE_A@$TOKEN" | jq -r .Holding.balance
```

Only the config's `authority` can move it. Admin messages go to the authority's own AMM actor,
which signs and forwards them to the config. Withdraw an amount of one token to an existing
holding of that token:

```bash
FEES_A=$(spel --idl artifacts/token-idl.json --program "$TOKEN" inspect "$FEE_A@$TOKEN" \
  | jq -r .Holding.balance)

spel --idl artifacts/amm-idl.json --program "$AMM" --fee-payer "$PAYER" send \
  --root "$AUTHORITY" --signer "$AUTHORITY" --no-auto-actors --actor "$CONFIG@$AMM" \
  --actor "$FEE_A@$TOKEN" --actor "$HOLDING_A@$TOKEN" \
  -- withdraw-protocol-fees --config "$CONFIG" --token "$DEF_A" --destination "$HOLDING_A" \
  --amount "$FEES_A"
```

- `--token` selects the protocol-fee PDA, so one call drains one token; repeat with
  `protocol_fee_b` and `$DEF_B`.
- A sender other than the stored authority is refused (`sender is not the AMM admin
  authority`).

Hand the role to another account the same way (the new authority need not sign):

```bash
wallet account new public --label amm-admin
NEW_AUTHORITY=$(id amm-admin)
spel --idl artifacts/amm-idl.json --program "$AMM" --fee-payer "$PAYER" send \
  --root "$AUTHORITY" --signer "$AUTHORITY" --no-auto-actors --actor "$CONFIG@$AMM" \
  -- update-config --config "$CONFIG" --new-authority "$NEW_AUTHORITY"
AUTHORITY=$NEW_AUTHORITY
```

See [AMM protocol fees](./amm-protocol-fees.md) for the full model.

---

## 14. Faucet: claim tokens

The **token-mint-authority** program is a permissionless faucet: a token whose
`mint_authority` is the faucet's PDA for its token program (step 3) can be claimed by anyone,
a fixed 10,000 tokens (18 decimals) per claim, rate-limited to **once per 24 h per
`(claimant, definition)`**.

The claimant's own faucet actor is the root and signs. The allowance PDA is per claimant and
definition. Here the claimant's own account receives the tokens: its holding is fresh, and
the claimant's signature also authorizes its initialization:

```bash
wallet account new public --label faucet-claimant
CLAIMANT=$(id faucet-claimant)
ALLOWANCE=$(cargo run -q -p token_mint_authority_program --example faucet_allowance -- \
  "$FAUCET" "$TOKEN" "$CLAIMANT" "$DEF_A" | awk '$1=="base58:" {print $2}')

spel --idl artifacts/token_mint_authority-idl.json --program "$FAUCET" --fee-payer "$PAYER" send \
  --root "$CLAIMANT" --signer "$CLAIMANT" --no-auto-actors \
  --actor "$ALLOWANCE" --actor "$CLOCK_ACTOR" \
  --actor "$CLAIMANT@$TOKEN" --actor "$FAUCET_AUTHORITY@$TOKEN" --actor "$DEF_A@$TOKEN" \
  -- faucet-mint --token-program-id "$TOKEN" --definition "$DEF_A" --to "$CLAIMANT"
spel --idl artifacts/token-idl.json --program "$TOKEN" inspect "$CLAIMANT@$TOKEN"
```

- To credit another account's holding `<HOLDING>`, declare it under both programs
  (`--actor <HOLDING>` and `--actor <HOLDING>@$TOKEN`), and add `--signer <HOLDING>` when that
  holding is still empty. An existing holding must hold the claimed token.
- A second claim for the same `(claimant, definition)` within 24 h is refused; it changes
  neither the allowance nor the balance.

---

## 15. Stablecoin

[`docs/stablecoin/README.md`](stablecoin/README.md) is the program's spec; its §9.5 lists the
root, the declared actors and the signers of every stablecoin message.

**Resumable deployment**

Run `make setup-workspace-tools` to build the pinned wallet and SPEL. The setup
scripts put this checkout's `target/debug` first on `PATH`. Run
`source scripts/workspace-env.sh` to use the same tools interactively.
The standalone runner needs Python 3.9 or later, jq, Cargo and a configured
wallet. Use account labels or public account ids from that wallet.

For a local smoke test, create the four accounts below in the wallet once.
Use an existing funded account for `FEE_PAYER`. Choose both debt limits in raw
atomic units for your deployment. The example limits are test fixtures.

```bash
for label in stablecoin-admin stablecoin-oracle-source collateral-def collateral-holding; do
  wallet account new public --label "$label"
done
export FEE_PAYER="$PAYER"
STABLECOIN_ADMIN=stablecoin-admin STABLECOIN_ORACLE_SOURCE=stablecoin-oracle-source \
  COLLATERAL_DEFINITION=collateral-def COLLATERAL_HOLDING=collateral-holding \
  STABLECOIN_MINIMUM_DEBT_AMOUNT=10 STABLECOIN_DEBT_CEILING=1000000 \
  make deploy-stablecoin
```

`make deploy-stablecoin` runs
`apps/stablecoin/tests/testnet/setup-stablecoin-testnet.sh`. It uses the
sequencer in the wallet configuration. Set `SEQUENCER_ADDR` to override it
for one invocation. The runner leaves the saved connection unchanged and
registers new headers and segments in the selected wallet. Keep its keys.
The source and payer sign new transactions. The admin signs only when
also serving as the payer or another signer.

The runner builds missing programs through `make build-programs` (Docker
and BuildKit). Set `TOKEN_BIN`, `TWAP_BIN` or `STABLECOIN_BIN` to use a
specific guest instead. Set the program ids below to reuse existing headers.
A deployed header identifies an instance. Its ImageID identifies the code.
The runner checks the deployed ImageID after each upload and again on resume.

By default, each channel gets a directory at
`target/deployments/stablecoin/<channel-id>/`. Set `DEPLOYMENT_DIR` for
a separate instance. Keep the hidden `.progress.json` checkpoint. Retry
`make deploy-stablecoin` with the same wallet, endpoint, payer and directory
after an interruption. The checkpoint restores the selected accounts,
settings and program ids. The runner rechecks actor state before sending.
If an upload failed between segments, the retry allocates new segments
for the same header. Already uploaded segments may have incurred fees.

After verification, `deployment.json` contains the channel, program ids,
ImageIDs and actor bindings. The runner keeps verified binary snapshots in
that directory, with a null path for adopted programs with no local build.
Source `deployment.env` for the corresponding shell variables, including
`STABLECOIN_ADMIN_ID`, `FREEZE_AUTHORITY_ID` and `ORACLE_PRICE_ACCOUNT_ID`.
The addresses in these files are public. The original
wallet configuration and credentials stay outside the deployment directory.

To adopt an existing price actor, supply all three deployed program ids
and `MARKET_PRICE_ORACLE_ID` in place of `STABLECOIN_ORACLE_SOURCE`. The
runner verifies the price and the stablecoin/collateral pair under the
selected TWAP program. A key-driven price needs a keeper after seeding.

**Direct invocation**

`scripts/deploy-stablecoin.sh` deploys and initializes the stablecoin with
the key-owned oracle of 15.2 (15.1–15.4 in that variant; options in its header):

```bash
STABLECOIN_ADMIN=<ADMIN> STABLECOIN_ORACLE_SOURCE=<ORACLE_SOURCE> \
  COLLATERAL_DEFINITION=<COLLATERAL_DEF> COLLATERAL_HOLDING=<COLLATERAL_HOLDING> \
  STABLECOIN_MINIMUM_DEBT_AMOUNT=<MINIMUM_DEBT_ATOMIC_UNITS> \
  STABLECOIN_DEBT_CEILING=<DEBT_CEILING_ATOMIC_UNITS> \
  scripts/deploy-stablecoin.sh
```

- `COLLATERAL_HOLDING` set: creates the collateral token (or reuses it if it already
  exists). Omit it to use an existing collateral token; then `TOKEN_PROGRAM_ID` is required,
  since the stablecoin moves its collateral and its own token through one token program.
- `TOKEN_PROGRAM_ID` / `TWAP_PROGRAM_ID` / `STABLECOIN_PROGRAM_ID`: reuse programs that
  are already deployed (their header account ids) instead of deploying them.
- `FEE_PAYER`: the funded account that pays every fee; defaults to `STABLECOIN_ADMIN`.
- Both debt limits are required operator choices: exact unsigned `u128` decimals
  in raw stablecoin atomic units, with `0 < minimum <= ceiling`. They have no defaults.
- Each step skips what is already on-chain, so a re-run with the same program ids resumes.
  An existing engine keeps its parameters: the manifest records the engine's admin, freeze
  authority and debt limits, and the script warns when one differs from the environment.
- Writes every id, both debt limits and the oracle's accounts (schema version 3) to
  `target/stablecoin-deployment.json`.

The isolated AMM test setup (`apps/amm/tests/testnet/setup-amm-testnet.sh`)
passes its deployed headers and creates separate collateral with the faucet
PDA as mint authority. Set `DEPLOY_STABLECOIN=0` to skip that step. To
mint more collateral, follow §14 with the `collateralDefinition` in
`apps/amm/tests/testnet/stablecoin.json`. The setup runs with
explicit smoke-test fixtures of 10 and 1,000,000 raw atomic units, respectively.
Override its `STABLECOIN_MINIMUM_DEBT_AMOUNT` and `STABLECOIN_DEBT_CEILING` for
other test scenarios; these fixture amounts are not production recommendations.

Its oracle window is `STABLECOIN_ORACLE_WINDOW_DURATION`, default `16384000`: set `172800000`
on testnet (step 10). The steps below default to the other oracle, a stablecoin/collateral
pool's TWAP, and open the market (15.5).

**Which market price oracle.** The oracle quotes the stablecoin's market price in the
collateral. It only steers the redemption rate: borrowing never reads it, and
collateralization uses the redemption price. `Initialize` stores the oracle's address and
program without reading them, so the oracle need not exist yet. Two choices:

- **A stablecoin/collateral pool's TWAP (the spec's "Day 0" launch, below).** The pool can
  only exist once stablecoin has been borrowed, but every address in the chain is a PDA, so
  the price account's address is known up front: the stablecoin definition from the
  stablecoin's id, the pool from the AMM config and the two definitions, its price account
  from the pool and the window. Until the pool and its oracle exist, the controller can't
  run and the redemption price holds; then it reads a real market price.
- **A key-owned source (15.2).** A wallet account sets the price by hand, starting at 1.0. It
  works from day one, but the price is whatever the key sends. The admin can switch later
  with `set-market-price-oracle`.

### 15.1 Collateral and derivation

Give the stablecoin its own collateral token, created like step 3's, with the faucet as mint
authority so testnet users can claim collateral (step 14). It must live under the same token
program as the stablecoin:

```bash
for label in collateral-def collateral-holding stablecoin-admin; do
  wallet account new public --label "$label"
done
COLLATERAL_DEF=$(id collateral-def); COLLATERAL_HOLDING=$(id collateral-holding)
ADMIN=$(id stablecoin-admin)   # admin and freeze authority; stored only, it need not sign
spel --idl artifacts/token-idl.json --program "$TOKEN" --fee-payer "$PAYER" send \
  --root "$COLLATERAL_DEF" --signer "$COLLATERAL_DEF" --signer "$COLLATERAL_HOLDING" \
  -- new-definition --name "Collateral" --total-supply 1000000000000000000000 \
  --mint-authority "$FAUCET_AUTHORITY" --holding "$COLLATERAL_HOLDING"
```

Every stablecoin PDA derives from the stablecoin's program id, so a redeploy means new PDAs
and a fresh initialization. Positions stored by an earlier actor-model build don't decode,
so deploy this build to a fresh header. Derive the stablecoin's PDAs, then the pool its
oracle will read, with the stablecoin as token A so the price quotes stablecoin in collateral:

```bash
SC_PDAS=$(cargo run -q -p stablecoin_program --example stablecoin_pdas -- "$STABLECOIN")
echo "$SC_PDAS"
ENGINE=$(awk '$1=="engine" {print $2}' <<<"$SC_PDAS")
STABLECOIN_DEF=$(awk '$1=="stablecoin_definition" {print $2}' <<<"$SC_PDAS")
SURPLUS=$(awk '$1=="surplus_holding" {print $2}' <<<"$SC_PDAS")

SC_AMM_PDAS=$(cargo run -q -p amm_program --example amm_pdas -- \
  "$AMM" "$OWNER" "$TWAP" "$STABLECOIN_DEF" "$COLLATERAL_DEF")
scpda() { awk -v k="$1" '$1==k {print $2}' <<<"$SC_AMM_PDAS"; }
SC_POOL=$(scpda pool); SC_TICK=$(scpda current_tick_account)
SC_VAULT_A=$(scpda vault_a); SC_VAULT_B=$(scpda vault_b)
SC_LP_DEF=$(scpda pool_definition_lp); SC_LP_LOCK=$(scpda lp_lock_holding)
SC_FEE_A=$(scpda protocol_fee_a); SC_FEE_B=$(scpda protocol_fee_b)

SC_WINDOW=$WINDOW
SC_ORACLE_PDAS=$(cargo run -q -p twap_oracle_program --example twap_oracle_pdas -- \
  "$TWAP" "$SC_POOL" "$AMM" "$SC_WINDOW")
SC_OBSERVATIONS=$(awk '$1=="price_observations" {print $2}' <<<"$SC_ORACLE_PDAS")
SC_PRICE=$(awk '$1=="oracle_price_account" {print $2}' <<<"$SC_ORACLE_PDAS")
```

### 15.2 (Alternative) A key-owned oracle

<details>
<summary>Use a wallet account as the price source instead of the pool</summary>

Run this instead of 15.1's pool derivation; 15.3 then stores its `$SC_PRICE`. The source's
current-tick actor lives on its own account, and it signs both transactions:

```sh
wallet account new public --label stablecoin-oracle-source
ORACLE_SOURCE=$(id stablecoin-oracle-source)
SC_ORACLE_PDAS=$(cargo run -q -p twap_oracle_program --example twap_oracle_pdas -- \
  "$TWAP" "$ORACLE_SOURCE" key "$SC_WINDOW")
SC_OBSERVATIONS=$(awk '$1=="price_observations" {print $2}' <<<"$SC_ORACLE_PDAS")
SC_PRICE=$(awk '$1=="oracle_price_account" {print $2}' <<<"$SC_ORACLE_PDAS")

# The source's current-tick actor, at the opening price (1.0 collateral per stablecoin).
spel --idl artifacts/twap_oracle-idl.json --program "$TWAP" --fee-payer "$PAYER" send \
  --root "$ORACLE_SOURCE" --signer "$ORACLE_SOURCE" --no-auto-actors \
  -- create-current-tick-account --initial-price 18446744073709551616

# The window's observations and price actors, quoting the stablecoin in the collateral.
spel --idl artifacts/twap_oracle-idl.json --program "$TWAP" --fee-payer "$PAYER" send \
  --root "$ORACLE_SOURCE" --signer "$ORACLE_SOURCE" --no-auto-actors \
  --actor "$CLOCK_ACTOR" --actor "$SC_OBSERVATIONS@$TWAP" --actor "$SC_PRICE@$TWAP" \
  -- create-price-accounts --window-duration "$SC_WINDOW" \
  --base-asset "$STABLECOIN_DEF" --quote-asset "$COLLATERAL_DEF"
```

`--initial-price` is **Q64.64** (`2^64` = 1.0). To move the price, the source sends
`update-current-tick`, then anyone sends `record-tick` and `publish-price` to its
current-tick actor (steps 11–12, with `--root "$ORACLE_SOURCE@$TWAP"`). Skip 15.5's pool.

</details>

### 15.3 Initialize

The root is the program account, signed by the header's key. The signature authorizes both
`program@stablecoin` and `program@token`, the stablecoin definition's empty initial holding:

```bash
spel --idl artifacts/stablecoin-idl.json --program "$STABLECOIN" --fee-payer "$PAYER" send \
  --root "$STABLECOIN" --signer "$STABLECOIN" --no-auto-actors \
  --actor "$STABLECOIN_DEF@$TOKEN" --actor "$STABLECOIN@$TOKEN" --actor "$SURPLUS@$TOKEN" \
  --actor "$ENGINE@$STABLECOIN" --actor "$CLOCK_ACTOR" \
  -- initialize \
  --initial-admin-account-id "$ADMIN" \
  --freeze-authority-account-id "$ADMIN" \
  --token-program-id "$TOKEN" \
  --collateral-definition-id "$COLLATERAL_DEF" \
  --market-price-oracle-id "$SC_PRICE" \
  --market-price-oracle-program-id "$TWAP" \
  --initial-stability-fee-per-millisecond 1000000000001500000000000000 \
  --initial-controller-proportional-gain 1000000000 \
  --initial-controller-integral-gain 0 \
  --initial-minimum-collateralization-ratio 1500000000000000000000000000 \
  --minimum-milliseconds-between-rate-updates 60000 \
  --maximum-oracle-price-age-milliseconds 86400000 \
  --initial-redemption-price 1000000000000000000000000000 \
  --stablecoin-name "LEZ Stablecoin" \
  --minimum-debt-amount 10000000000000000000 \
  --debt-ceiling 1000000000000000000000000
```

> Rates, ratios and prices are 27-decimal fixed point: ~5%/year fee, 150% ratio, a
> redemption price of 1.0 collateral per stablecoin. Debt limits are raw atomic units, not
> fixed point, and have no defaults: these are 10 and 1,000,000 stablecoin at 18 decimals
> (the AMM test setup's fixtures, `10` and `1000000` atomic units, only suit smoke tests). A
> second `Initialize` is refused, so run it **once**. The floor applies when normalized debt
> changes (zero debt is allowed). The ceiling admits new borrowing against aggregate accrued
> debt; interest may exceed it and repayment remains available subject to the floor.

### 15.4 Verify

```bash
spel --idl artifacts/stablecoin-idl.json --program "$STABLECOIN" \
  inspect "$ENGINE@$STABLECOIN"                         # Engine: parameters, fee, redemption
spel --idl artifacts/token-idl.json --program "$TOKEN" inspect "$STABLECOIN_DEF@$TOKEN"
spel --idl artifacts/token-idl.json --program "$TOKEN" inspect "$SURPLUS@$TOKEN"
```

The permissionless fee poke confirms the engine reads the clock (`last_accrued_at` moves):

```bash
spel --idl artifacts/stablecoin-idl.json --program "$STABLECOIN" --fee-payer "$PAYER" send \
  --root "$ENGINE" --no-auto-actors --actor "$CLOCK_ACTOR" \
  --actor "$STABLECOIN_DEF@$TOKEN" --actor "$SURPLUS@$TOKEN" \
  -- accrue-stability-fee
```

### 15.5 Open the market

A position is the stablecoin's state on its owner's own account. Here the collateral
holding owns it, so its one signature covers the position and the collateral it deposits.
It deposits 600 collateral and borrows 200 stablecoin (300%) into a fresh stablecoin
holding, which must exist first:

```bash
SC_VAULT=$(cargo run -q -p stablecoin_program --example stablecoin_pdas -- \
  "$STABLECOIN" "$COLLATERAL_HOLDING" | awk '$1=="position_vault" {print $2}')
spel --idl artifacts/stablecoin-idl.json --program "$STABLECOIN" --fee-payer "$PAYER" send \
  --root "$COLLATERAL_HOLDING" --signer "$COLLATERAL_HOLDING" --no-auto-actors \
  --actor "$ENGINE@$STABLECOIN" --actor "$SC_VAULT@$TOKEN" \
  --actor "$COLLATERAL_DEF@$TOKEN" --actor "$COLLATERAL_HOLDING@$TOKEN" \
  -- open-position --collateral-holding "$COLLATERAL_HOLDING" \
  --initial-collateral-amount 600000000000000000000

wallet account new public --label stablecoin-holding
SC_HOLDING=$(id stablecoin-holding)
spel --idl artifacts/token-idl.json --program "$TOKEN" --fee-payer "$PAYER" send \
  --root "$SC_HOLDING" --signer "$SC_HOLDING" -- initialize-holding --definition "$STABLECOIN_DEF"

spel --idl artifacts/stablecoin-idl.json --program "$STABLECOIN" --fee-payer "$PAYER" send \
  --root "$COLLATERAL_HOLDING" --signer "$COLLATERAL_HOLDING" --no-auto-actors \
  --actor "$ENGINE@$STABLECOIN" --actor "$CLOCK_ACTOR" --actor "$STABLECOIN_DEF@$TOKEN" \
  --actor "$SURPLUS@$TOKEN" --actor "$SC_HOLDING@$TOKEN" \
  -- generate-debt --to "$SC_HOLDING" --amount 200000000000000000000
spel --idl artifacts/stablecoin-idl.json --program "$STABLECOIN" \
  inspect "$COLLATERAL_HOLDING@$STABLECOIN"            # Position: collateral, normalized debt
```

The normalized debt is the borrowed amount divided by the fee accumulator, so it reads
slightly below 200.

Seed the pool at the redemption price (step 6, with the stablecoin as token A), open its
price accounts at the address `Initialize` stored (step 10), then record and publish (steps
11–12):

```bash
wallet account new public --label stablecoin-amm-lp
SC_HOLDING_LP=$(id stablecoin-amm-lp)
spel --idl artifacts/amm-idl.json --program "$AMM" --fee-payer "$PAYER" send \
  --root "$CONFIG@$AMM" --signer "$SC_HOLDING" --signer "$COLLATERAL_HOLDING" \
  --signer "$SC_HOLDING_LP" --no-auto-actors --actor "$SC_POOL@$AMM" \
  --actor "$SC_HOLDING@$TOKEN" --actor "$COLLATERAL_HOLDING@$TOKEN" --actor "$SC_HOLDING_LP@$TOKEN" \
  --actor "$STABLECOIN_DEF@$TOKEN" --actor "$COLLATERAL_DEF@$TOKEN" \
  --actor "$SC_VAULT_A@$TOKEN" --actor "$SC_VAULT_B@$TOKEN" \
  --actor "$SC_FEE_A@$TOKEN" --actor "$SC_FEE_B@$TOKEN" --actor "$SC_LP_DEF@$TOKEN" \
  --actor "$SC_LP_LOCK@$TOKEN" --actor "$SC_TICK@$TWAP" --actor "$CLOCK_ACTOR" \
  -- new-definition --config "$CONFIG" \
  --definition-token-a-id "$STABLECOIN_DEF" --definition-token-b-id "$COLLATERAL_DEF" \
  --user-holding-a "$SC_HOLDING" --user-holding-b "$COLLATERAL_HOLDING" \
  --user-holding-lp "$SC_HOLDING_LP" \
  --token-a-amount 100000000000000000000 --token-b-amount 100000000000000000000 \
  --deadline 18446744073709551615

spel --idl artifacts/amm-idl.json --program "$AMM" --fee-payer "$PAYER" send \
  --root "$SC_POOL@$AMM" --no-auto-actors --actor "$SC_TICK@$TWAP" --actor "$CLOCK_ACTOR" \
  --actor "$SC_OBSERVATIONS@$TWAP" --actor "$SC_PRICE@$TWAP" \
  -- create-price-accounts --window-duration "$SC_WINDOW"

sleep $(( SC_WINDOW / 2048 / 1000 + 5 ))   # one sampling interval
spel --idl artifacts/twap_oracle-idl.json --program "$TWAP" --fee-payer "$PAYER" send \
  --root "$SC_TICK@$TWAP" --no-auto-actors --actor "$CLOCK_ACTOR" --actor "$SC_OBSERVATIONS@$TWAP" \
  -- record-tick --window-duration "$SC_WINDOW"
spel --idl artifacts/twap_oracle-idl.json --program "$TWAP" --fee-payer "$PAYER" send \
  --root "$SC_TICK@$TWAP" --no-auto-actors --actor "$CLOCK_ACTOR" --actor "$SC_OBSERVATIONS@$TWAP" \
  --actor "$SC_PRICE@$TWAP" -- publish-price --window-duration "$SC_WINDOW"
```

The engine now reads its market price. A `refresh-globals` that consults the oracle runs the
controller (the redemption's `last_updated_at` moves) and mints the accrued fees to the
surplus holding:

```bash
spel --idl artifacts/stablecoin-idl.json --program "$STABLECOIN" --fee-payer "$PAYER" send \
  --root "$ENGINE" --no-auto-actors --actor "$CLOCK_ACTOR" --actor "$STABLECOIN_DEF@$TOKEN" \
  --actor "$SURPLUS@$TOKEN" --actor "$SC_PRICE@$TWAP" -- refresh-globals --consult-oracle true
spel --idl artifacts/stablecoin-idl.json --program "$STABLECOIN" \
  inspect "$ENGINE@$STABLECOIN" | jq '.Engine.redemption'
```

At a market price equal to the redemption price the rate stays 1.0; trades that move the
pool's price start steering it. Like step 12's price, this one goes stale unless a keeper
keeps recording and publishing (`maximum_oracle_price_age_milliseconds`, at most a day).

Positions (open, deposit, borrow, repay, withdraw, close) are owner messages to the owner's
own stablecoin actor; the spec's §9.5 lists each one's actors and signers.

---

## Gotchas

- **Redeploy ⇒ new program id ⇒ new PDAs.** Each deploy goes to a fresh header, so redo a
  program's setup after redeploying it: the config, pool, faucet authority and stablecoin
  addresses are functions of the program ids. (A rebuild alone changes nothing until you
  deploy it.)
- **Check the exit status, not the output.** `0` means a declared actor changed; `2` means
  simulation refused the call or nothing changed. Read the reason spel prints, and verify
  with `spel inspect`.
- **Declare everything the message reaches.** A message to an undeclared actor fails the
  transaction (`UndeclaredActor`), and a token credit to an undeclared public holding does
  too (`UnboundAsyncDestination`): a public holding never takes a deferred credit. Each step
  above declares the full set.
- **Name foreign actors as `<account>@<program>`.** A bare account is that account under
  `--program`; the token holdings, the clock and the oracle actors live under other programs.
- **A signature authorizes only the root call.** `--signer` authorizes the declared actors on
  its account for the transaction's root message; handlers pass authority on only as explicit
  grants. A step that needs a holding's signature fails without it, even when the holding is
  declared.
- **Signatures are bound to the chain's zone.** The wallet signs for its sequencer's zone,
  or for `zone_id` when its config sets one. A `wallet` or `spel` from an earlier LEZ can't
  send to a v0.4.1 chain, and a v0.4.1 sequencer's genesis config needs a `salt`.
- **Pass `--fee-payer`.** Otherwise the first signer pays, and fresh signers hold nothing.
- **The wallet password comes from `LEE_WALLET_PASSWORD` or a TTY.** Piping it on stdin fails
  with `Device not configured`; an empty value means unencrypted storage.
- **`spel pda` does NOT match these PDAs.** It uses a padded-bytes seed scheme; the core
  crates hash with SHA-256. Use the `examples/*_pdas` helpers (step 4).
- **The clock's program id changes between LEZ versions.** Read it with
  `spel inspect <clock account>` rather than hard-coding it.
- **Pick TWAP windows from the block gaps** (step 10). `publish-price` needs a tick recorded
  within `window / 512`, and that must exceed the longest block gap: about 2 h on 15 s
  blocks, 48 h (`172800000`) on testnet. Shorter windows record but never publish.
- **`record-tick` and `publish-price` can do nothing and still exit `0`.** A tick within a
  sampling interval (`window / 2048`) of the last observation, including the one
  `create-price-accounts` stores, isn't recorded; a publish with fewer than two observations
  writes nothing. The declared clock changes regardless. Wait an interval, and check
  `total_entries` and the price's `timestamp`.
- **Raise the wallet's polling on slow chains** (step 0). With the local defaults the wallet
  gives up on testnet's minute-long blocks, and a deploy aborts halfway.
- **A fresh `user_holding_lp` per pool.** It is bound to its pool's LP token, so re-creating
  a pool, or creating another, needs a new one.
- **Deploy accounts are single-use.** Segments are write-once: a failed deploy is retried with
  fresh accounts (`spel deploy` creates new ones each time).
- **Label and back up what you deploy.** Header keys upgrade programs and sign the
  stablecoin's `Initialize`; nothing but the wallet holds them, and nothing but a label says
  which account is which program.
- **Same `LEE_WALLET_HOME_DIR` everywhere.** Deploying with one wallet home and running spel
  with another points them at different networks and keys.
- **Stablecoin: configure the oracle address and its program together.**
  `--market-price-oracle-program-id` is the deployed oracle program's header id.
  `Initialize` accepts a missing oracle. A reply from another actor, or a price for another
  pair, is not used. If the configured address can't supply a price, create a valid oracle
  at another address and point the engine at it with `set-market-price-oracle` (an admin
  message). Fee accrual remains available.
- **Stablecoin: the oracle price goes stale.** Once it is older than
  `maximum_oracle_price_age_milliseconds` (at most one day), `update-redemption-rate`
  rejects it and `refresh-globals` skips the controller. Borrowing never reads it.
