#pragma once

#include <initializer_list>
#include <cstdint>
#include <string>
#include <vector>

#include <logos_json.h>
#include <logos_module_context.h>

// Universal Logos core module for the LEZ Stablecoin Program. Rust
// stablecoin_ffi owns typed codecs, PDA derivation, validation, and message
// serialization. This Qt-free adapter owns live reads and wallet submission.
class StablecoinModuleImpl : public LogosModuleContext {
public:
    StablecoinModuleImpl() = default;
    ~StablecoinModuleImpl() = default;

    /// Resolve the deployed program, engine, surplus, token definition and clock.
    LogosMap programInfo();

    /// Read the configured roles, asset pair, fee and borrowing limits from the engine.
    LogosMap protocolParameters();

    /// Read the stored fee accumulator and total normalized debt.
    LogosMap stabilityFeeAccumulator();

    /// Read the owner's stablecoin actor and derive its collateral vault.
    LogosMap positionAccount(const LogosMap& request);

    /// Read the stored redemption price, rate and controller state.
    LogosMap redemptionPriceState();

    /// Project the current fee accumulator and redemption price at the LEZ clock.
    LogosMap currentGlobalState();

    /// Project the collateral requirement and nominal debt for an owner.
    LogosMap positionHealth(const LogosMap& request);

    /// Quote the next controller update and return any timing or oracle blockers.
    LogosMap redemptionRateUpdateQuote();

    /// Accrue fees at the engine. The wallet signs for the fee payer.
    LogosMap accrueStabilityFee(const std::string& caller_id, const std::string& fee_payer_id);

    /// Request a controller update using the bound price actor's on-chain reply.
    LogosMap updateRedemptionRate(const std::string& caller_id, const std::string& fee_payer_id);

    /// Accrue fees and consult the bound oracle when its actor is available.
    LogosMap refreshGlobals(const std::string& caller_id, const std::string& fee_payer_id);

    /// Create the engine and token actors with the program account as signer.
    LogosMap initializeProgram(const LogosMap& request);

    /// Open a position on the owner account, optionally transferring initial collateral.
    LogosMap openPosition(const LogosMap& request);

    /// Transfer collateral from a signed source holding into the position vault.
    LogosMap depositCollateral(const LogosMap& request);

    /// Burn up to the requested amount from a signed stablecoin holding.
    LogosMap repayDebt(const LogosMap& request);

    /// Transfer collateral from the vault to the specified holding.
    LogosMap withdrawCollateral(const LogosMap& request);

    /// Mint stablecoins to the specified holding against the position.
    LogosMap generateDebt(const LogosMap& request);

    /// Clear the owner's position after its debt and collateral reach zero.
    LogosMap closePosition(const LogosMap& request);

    /// Accrue at the current rate, then set the new rate.
    LogosMap setStabilityFeePerMillisecond(const LogosMap& request);

    /// Set the minimum collateralization ratio.
    LogosMap setMinimumCollateralizationRatio(const LogosMap& request);

    /// Set the minimum position debt and aggregate debt ceiling together.
    LogosMap setDebtLimits(const LogosMap& request);

    /// Set the proportional and integral gains together.
    LogosMap setControllerGains(const LogosMap& request);

    /// Set the minimum controller interval and maximum oracle age.
    LogosMap setTimingParameters(const LogosMap& request);

    /// Transfer the admin role to the specified account.
    LogosMap setAdmin(const LogosMap& request);

    /// Set the account authorized to freeze the protocol.
    LogosMap setFreezeAuthority(const LogosMap& request);

    /// Bind the market price oracle by account and program.
    LogosMap setMarketPriceOracle(const LogosMap& request);

    /// Freeze the protocol using the configured freeze authority.
    LogosMap freeze(const LogosMap& request);

    /// Unfreeze the protocol using the configured freeze authority.
    LogosMap unfreeze(const LogosMap& request);

private:
    using Operation = char* (*)(const char*);
    enum class Read {
        Engine, Position, WithdrawalTransfer, CollateralHolding, StablecoinHolding,
        StablecoinDefinition, CollateralDefinition, ConfiguredOracle, InitialOracle,
        ReplacementOracle, Clock
    };

    std::vector<std::uint8_t> loadStablecoinBinary() const;
    nlohmann::json stablecoinProgramInfo(std::string& error);
    std::string normalizeAccountId(const std::string& id);
    bool requireWalletSigners(const std::vector<std::string>& signer_ids, std::string& error);
    nlohmann::json readPublicAccount(const std::string& account_id);
    LogosMap invoke(Operation op, const LogosMap& input, std::initializer_list<Read> reads,
                    const char* result_key = nullptr, bool submit = true);
    LogosMap submitPlan(const nlohmann::json& plan, const std::string& program,
                        const std::string& fee_payer);

    bool programInfoResolved_ = false;
    std::string programInfoJson_;
};
