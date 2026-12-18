# Stablecoin core module

`stablecoin_module` 0.3 exposes the LEZ 0.4 stablecoin program to Logos applications through `lez_core` 0.8.1 at [`c4a403de`](https://github.com/logos-blockchain/logos-execution-zone-module/commit/c4a403de2e8a9eb5b02e51890090b636740956d3), the revision `flake.nix` pins. An earlier 0.8.1 build reports the same version but drops actor authorization, so a transaction that needs an account's authorization reverts. The C++ adapter reads public accounts and submits transactions through the connected wallet. Its Rust library, `stablecoin_ffi`, selects the actor state for each program, derives addresses, checks requests and encodes the Borsh `stablecoin_core::Message`.

## Connect to a deployment

Set `STABLECOIN_PROGRAM_ID` on the module host to the deployed program **account address**, in base58 or 64-character hex. Optionally set `STABLECOIN_PROGRAM_BIN` to the deployable binary. On discovery the module checks its RISC Zero ImageID against the program loader's header at that address. A missing header returns `program_header_unavailable`. Different bytecode returns `program_binary_mismatch`. Set `STABLECOIN_DEBUG=1` for adapter diagnostics.

For local TWAP price previews, set `TWAP_ORACLE_PROGRAM_ID` on the module host to the deployed TWAP program's header account address in base58 or 64-character hex. The module interprets storage as TWAP only for that producer. With this setting unset, all producers use on-chain price reads. Direct Rust and C FFI clients can supply the same trusted program address as the optional `twapOracleProgramId` field in lowercase hex.

`programInfo()` returns `programId`, `engineId`, `stablecoinDefinitionId`, `surplusHoldingId` and `clockId`. Each has a lowercase hexadecimal companion, such as `engineIdHex`. `imageIdHex` is empty unless a binary was checked.

## Changes for 0.4 callers

- Protocol parameters, fee accrual and redemption state share a single stablecoin engine actor. The three read methods below return views of that actor. Use `engineId` for its account address.
- Each owner account has one position per stablecoin program. `positionId` equals `ownerId`. The module derives the collateral vault from the program and owner. Omit `positionNonce`. The legacy decimal string `"0"` also works. Any nonzero selector returns `bad_request`.
- The token definition and surplus holding are token-program actors at addresses derived from the stablecoin program. Supply references use `stablecoinDefinitionId` and fee proceeds go to `surplusHoldingId`.
- Use the actor-based program deployment with this module. Accounts from the earlier singleton and nonce-based layout require their matching client.

## Read methods

All methods return a map with `status` and `error`. Success has `status: "ok"` and an empty error string. Failure has `status: "error"` and a stable error code. Token amounts and timestamps are returned as decimal strings. Rates, prices and ratios use the program's fixed-point scale of 10²⁷. Debt limits are raw token amounts.

| Method | Result |
| --- | --- |
| `protocolParameters()` | `protocolParameters` contains roles, program and asset IDs, fees, collateral ratio, controller gains and timing, debt limits and freeze status. |
| `stabilityFeeAccumulator()` | `stabilityFeeAccumulator` contains stored accumulated rate, last accrual timestamp and total normalized debt. |
| `redemptionPriceState()` | `redemptionPriceState` contains stored price, rate per millisecond, integral term and last update timestamp. |
| `currentGlobalState()` | `currentGlobalState` contains the engine's anchors and their projections to the LEZ clock timestamp `projectedAt`. |
| `positionAccount({ownerId})` | `position` contains owner, position and vault IDs, collateral and normalized debt. A missing position returns `not_found` with its derived identity. |
| `positionHealth({ownerId})` | Returns projected debt, collateral value, required collateral, `isCollateralized` and `requirementSaturated` at the top level. |
| `redemptionRateUpdateQuote()` | Returns `canSubmit`, the current and market prices, prospective controller outputs and any blockers in `errors`. |

A custom producer can answer `ReadPrice` on an existing public account even if it stores no data there. For these producers, the quote includes an `oracle_quote_unavailable` warning. The market price, next redemption rate and next integral term are null. The current redemption price still comes from the engine and clock. When the update interval has elapsed, `canSubmit` is true and `code` is `oracle_quote_unavailable`. Before then, `canSubmit` is false and `code` is `blocked`.

A public account can contain several actors. The module selects the configured program's state for each read. If the wallet returns an empty reply, the module asks the sequencer to confirm that the account is missing. A failed read returns `account_read_failed`. Direct FFI clients can set `account.exists` to distinguish a present account with zero nonce and no actor data from a missing account.

When `lez_core` runs a local sequencer, set `STABLECOIN_SEQUENCER_RPC_URL` on the module host to the endpoint of the sequencer that the wallet uses. The default embedded endpoint is `http://127.0.0.1:3040`. A wallet opened with `force_rpc` uses its configured RPC endpoint instead. The setting takes priority for all retries. Without it, the module uses the wallet configuration only when there is no local sequencer. An unopened or unresponsive wallet returns `account_read_failed`.

The module uses the system trust store for HTTPS. For Basic Auth, it reads `wallet_config.json` from `LEE_WALLET_HOME_DIR` or the default `~/.lee/wallet`. For a custom config file, set `STABLECOIN_WALLET_CONFIG` on the module host to that file. The module sends the configured credentials only to the sequencer URL in that file.

## Submit transactions

Every request below requires `feePayerId`, a funded public wallet account. Provide account addresses as base58 or hex. Use decimal strings for amounts and parameters to preserve precision across language boundaries. Successful submission returns `transactionId`. Actor grants and fee payment are independent. The wallet must hold the fee payer and every account whose actor grants authorization.

### Initialization

Call `initializeProgram(request)` once per deployment. The program account signs for both its stablecoin and token actors. The program creates the engine, stablecoin definition and surplus holding.

| Request fields | Meaning |
| --- | --- |
| `adminId`, `freezeAuthorityId` | Initial admin and freeze authority. |
| `tokenProgramId`, `collateralDefinitionId` | Token program and existing collateral definition. |
| `marketPriceOracleId`, `marketPriceOracleProgramId` | Bound price account and producer. A TWAP price may quote the stablecoin and collateral in either order. The module reports the market price in collateral per stablecoin. The price actor may be created after initialization. |
| `stablecoinName`, `minimumDebtAmount`, `debtCeiling` | Name in 1–64 UTF-8 bytes, positive debt floor and aggregate ceiling at least equal to the floor. |
| `initialStabilityFeePerMillisecond`, `initialMinimumCollateralizationRatio`, `initialRedemptionPrice` | Fixed-point fee multiplier, minimum collateral ratio and starting price. |
| `initialControllerProportionalGain`, `initialControllerIntegralGain` | Initial controller gains. |
| `minimumMillisecondsBetweenRateUpdates`, `maximumOraclePriceAgeMilliseconds` | Controller interval and maximum observation age, in milliseconds. |

### Positions

Each request includes `ownerId` and `feePayerId`. The owner authorizes its stablecoin actor.

| Method | Additional request fields | Token authorization |
| --- | --- | --- |
| `openPosition` | `initialCollateralAmount`, `userCollateralHoldingId` | Source holding signs for a positive deposit. |
| `depositCollateral` | `amount`, `userCollateralHoldingId` | Source holding signs for a positive deposit. |
| `generateDebt` | `amount`, `userStablecoinHoldingId` | Mints to the destination holding. |
| `repayDebt` | `amount`, `userStablecoinHoldingId` | Source holding authorizes the burn. The amount is a maximum and repayment is capped at outstanding debt. |
| `withdrawCollateral` | `amount`, `userCollateralHoldingId` | The position authorizes its vault to transfer to the destination. |
| `closePosition` | None | Clears the position after recorded collateral and debt reach zero. |

A withdrawal request can use these fields.

```json
{
  "ownerId": "<owner address>",
  "userCollateralHoldingId": "<destination collateral holding>",
  "amount": "250",
  "feePayerId": "<payer address>"
}
```

### Maintenance and administration

`accrueStabilityFee(callerId, feePayerId)`, `updateRedemptionRate(callerId, feePayerId)` and `refreshGlobals(callerId, feePayerId)` use the engine as an unsigned root actor. The first argument remains for compatibility. A strict rate update requires `canSubmit`. The engine validates the producer's reply during execution.

Refresh requests a price from a custom producer whenever its public account exists. For the configured TWAP program, refresh requires a stored price for the correct asset pair. If the account is missing or the configured TWAP has no such price, refresh accrues fees only.

Admin requests include the current `adminId` and `feePayerId`. The admin's stablecoin actor authorizes each change.

| Method | Additional request fields |
| --- | --- |
| `setStabilityFeePerMillisecond` | `newRate`. Accrues fees at the previous rate before applying the change. |
| `setMinimumCollateralizationRatio` | `newRatio` |
| `setDebtLimits` | `minimumDebtAmount`, `debtCeiling` |
| `setControllerGains` | `newProportionalGain`, `newIntegralGain` |
| `setTimingParameters` | `newMinimumMillisecondsBetweenRateUpdates`, `newMaximumOraclePriceAgeMilliseconds` |
| `setAdmin` | `newAdminId` |
| `setFreezeAuthority` | `newFreezeAuthorityId` |
| `setMarketPriceOracle` | `newOracleId`, `newOracleProgramId` |

The admin message `ResetRedemptionRateController` has no module method.

`freeze` and `unfreeze` take `freezeAuthorityId` and `feePayerId`. The configured freeze authority signs the request.

## Build and test

Run from the repository root.

```bash
cargo test -p stablecoin_ffi
RISC0_DEV_MODE=1 cargo test -p integration_tests --test stablecoin module::
nix build .#stablecoin-module .#stablecoin-module-tests -L
```

The integration test submits the module's generated actor grants and message bytes to the deployed test guests. The C++ tests exercise the public module methods through a wallet double linked to the real Rust FFI.
