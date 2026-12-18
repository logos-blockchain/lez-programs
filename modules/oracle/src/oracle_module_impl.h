#pragma once

#include <mutex>
#include <string>
#include <vector>

#include <logos_json.h>
#include <logos_module_context.h>

// Universal Logos core module for the LEZ TWAP oracle. Public methods form the generated
// API, so this header deliberately uses only standard C++ and Logos JSON types. Rust
// oracle_ffi owns addresses, decoding and message encoding; lez_core owns wallet/account
// I/O and transaction submission.
//
// A feed is a price source's current-tick actor, plus per window an observations actor and
// a price actor. Every method takes a request map; `priceSourceId` names the source (base58
// or hex). A key source's current-tick actor lives on its own account; with
// `priceSourceProgramId` the source is that program's actor on `priceSourceId` (an AMM
// pool), whose current-tick actor is the program's PDA. A wallet signs only for its keys, so
// it creates, opens and updates key feeds only; anyone records and publishes for either kind.
//
// Numbers are decimal strings: prices Q64.64 (`18446744073709551616` is 1.0, quote per
// base), times and windows milliseconds. A window is at least 2048 ms (invalid_window).
//
// Every method answers {status:"ok", error:"", ...} or {status:"error", error:<code>}.
// Requests: bad_request (a missing or non-string field), invalid_account_id,
// invalid_numeric_value. Configuration: config_missing, invalid_program_id,
// invalid_program_binary, program_binary_mismatch. Reads: account_read_failed,
// invalid_account_data (an address holds another kind of oracle state). Anything else
// unexpected is backend_error.
//
// Every submitting method takes `feePayerId`: a funded wallet account that pays the fee,
// either a signer or another wallet account, which co-signs for the fee alone (a missing or
// malformed id is invalid_fee_payer). It answers already_initialized or account_not_initialized for an
// account the program would refuse in that state, and for key feeds source_not_signable
// unless the wallet holds the source's public key. transaction_refused (with `reason`, the
// wallet's error) when the wallet reports `success: false`; wallet_submission_failed on a
// transport failure or a reply that is not `{success: true, tx_hash}`. Success adds
// `transactionId` and the feed's addresses. A transaction id means the sequencer took the
// transaction: read the feed to see what it did (a record inside a sampling interval, or a
// publish before two observations, changes nothing).
class OracleModuleImpl : public LogosModuleContext {
public:
    /// {oracleProgramId}: the deployed oracle (its header account, base58 or hex). Empty
    /// clears the selection and restores TWAP_ORACLE_PROGRAM_ID. invalid_program_id leaves
    /// the previous selection.
    LogosMap setOracleProgramId(const LogosMap& request);

    /// {programId, programIdHex, imageIdHex}. An optional TWAP_ORACLE_PROGRAM_BIN must be the
    /// bytecode deployed at the program, behind an immutable header; its ImageID is
    /// `imageIdHex` (empty without a binary) and is never used as an address.
    LogosMap programInfo();

    /// {priceSourceId, priceSourceProgramId?, windowDurationMs?}: the feed's
    /// currentTickAccountId, and with a window priceObservationsId and priceAccountId (each
    /// also as ...Hex). Derived only; says nothing about what is on chain.
    LogosMap feedAddresses(const LogosMap& request);

    /// {priceSourceId, priceSourceProgramId?, windowDurationMs?}: the addresses, and what is
    /// on each: `currentTick` {source, tick, lastUpdatedMs}, `observations` {totalEntries,
    /// lastRecordedTick, newestTimestampMs, ...} and `price` {baseAssetId, quoteAssetId,
    /// price, priceFractionalBits, timestampMs, sourceId, confidenceInterval}, each null when
    /// the account has no oracle state.
    LogosMap feedState(const LogosMap& request);

    /// {priceSourceId, initialPrice, feePayerId}: a key creates its current-tick actor, on
    /// its own account, at the tick of `initialPrice`.
    LogosMap createCurrentTickAccount(const LogosMap& request);

    /// {priceSourceId, windowDurationMs, baseAssetId, quoteAssetId, feePayerId}: a key opens
    /// a window; its observations and price actors start at the current tick.
    LogosMap createPriceAccounts(const LogosMap& request);

    /// {priceSourceId, price, feePayerId}: a key reports its spot price.
    LogosMap updateCurrentTick(const LogosMap& request);

    /// {priceSourceId, priceSourceProgramId?, windowDurationMs, feePayerId}: anyone samples
    /// the current tick into the window, once per windowDurationMs / 2048.
    LogosMap recordTick(const LogosMap& request);

    /// {priceSourceId, priceSourceProgramId?, windowDurationMs, feePayerId}: anyone publishes
    /// the window's TWAP to its price actor, once it has two observations.
    LogosMap publishPrice(const LogosMap& request);

private:
    using Planner = char* (*)(const char*);

    // What a submitting method reads and plans.
    struct Operation {
        Planner planner;
        // Decimal-string fields passed on as they are.
        std::vector<const char*> numbers;
        // Account-id fields, normalized to hex.
        std::vector<const char*> ids;
        // The source signs: a key feed only.
        bool sourceSigns;
        bool window;
        // The window's accounts the plan checks.
        bool observations;
        bool price;
    };

    // The configured program, or {"error": <code>}.
    nlohmann::json resolveProgram();
    std::string normalizeAccountId(const std::string& id);
    nlohmann::json readPublicAccount(const std::string& account_id);
    // The wallet's public account ids, hex; null if it can't list them.
    nlohmann::json walletAccountIds();
    // The feed fields of `request` as oracle_ffi takes them, or {"error": <code>}.
    nlohmann::json feedRequest(const nlohmann::json& request,
                               const std::string& program_id_hex,
                               bool allow_program_source);
    // The feed's addresses, and its accounts read into `request`.
    nlohmann::json readFeed(nlohmann::json& request, bool observations, bool price);
    LogosMap runOperation(const LogosMap& request, const Operation& operation);
    LogosMap submitPlan(const nlohmann::json& plan,
                        const std::string& program_id_hex,
                        const std::string& fee_payer_id);

    std::mutex selectionMutex_;
    std::string oracleProgramId_;
};
