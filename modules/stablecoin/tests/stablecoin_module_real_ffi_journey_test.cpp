#include "stablecoin_module_impl.h"
#include "logos_sdk.h"
#include <logos_test.h>
#include <algorithm>
#include <cstdlib>
#include <optional>
#include <utility>

namespace {
using json = nlohmann::json;
const std::string PROGRAM(64, '1');
const std::string OWNER(64, '2');
const std::string TOKEN(64, '3');
const std::string COLLATERAL(64, '4');
const std::string PAYER(64, '5');
const std::string ORACLE(64, '6');
const std::string TX(64, 'a');
class ScopedEnvironment {
public:
    ScopedEnvironment(std::string name, const char* value) : name_(std::move(name)) {
        if (const char* previous = std::getenv(name_.c_str()); previous != nullptr) {
            previous_ = previous;
        }
        if (value == nullptr) {
            unsetenv(name_.c_str());
        } else {
            setenv(name_.c_str(), value, 1);
        }
    }

    ~ScopedEnvironment() {
        if (previous_.has_value()) {
            setenv(name_.c_str(), previous_->c_str(), 1);
        } else {
            unsetenv(name_.c_str());
        }
    }

    ScopedEnvironment(const ScopedEnvironment&) = delete;
    ScopedEnvironment& operator=(const ScopedEnvironment&) = delete;

private:
    std::string name_;
    std::optional<std::string> previous_;
};

struct Fixture {
    ScopedEnvironment program{"STABLECOIN_PROGRAM_ID", PROGRAM.c_str()};
    ScopedEnvironment binary{"STABLECOIN_PROGRAM_BIN", nullptr};
    ScopedEnvironment twap{"TWAP_ORACLE_PROGRAM_ID", nullptr};
    LogosModules modules;
    StablecoinModuleImpl module;

    Fixture() {
        module._logosCoreSetLogosModulesPtr_(&modules);
        modules.lez_core.inventory = json::array({
            {{"account_id", PAYER}, {"is_public", true}},
            {{"account_id", OWNER}, {"is_public", true}},
            {{"account_id", PROGRAM}, {"is_public", true}},
        });
        modules.lez_core.reply = json{{"success", true}, {"tx_hash", TX}}.dump();
    }
    void state(const std::string& account, const std::string& program, const std::string& data) {
        modules.lez_core.accounts[account] =
            json{{"nonce", "1"}, {"actor_states", json::array({{{"program", program}, {"data", data}}})}}
                .dump();
    }
    std::string seedEngine() {
        const auto info = module.programInfo();
        const std::string engine = info.at("engineIdHex");
        const std::string stable = info.at("stablecoinDefinitionIdHex");
        const std::string producer(64, '7');
        const std::string zero(32, '0');
        const std::string one = "01000000000000000000000000000000";
        const std::string ms = "0100000000000000";
        const std::string ray = "000000e83c80d09f3c2e3b0300000000";
        // StablecoinState::Engine, parameters, fee accumulator, redemption state and no pending reply.
        const auto parameters = OWNER + OWNER + TOKEN + stable + COLLATERAL + ORACLE + producer + ray +
                                zero + zero + ray + ms + ms + "00" + one + one;
        state(engine, PROGRAM, "00" + parameters + ray + ms + zero + ray + ray + zero + ms + "00");
        return engine;
    }
    LogosMap position() { return {{"ownerId", OWNER}, {"feePayerId", PAYER}}; }
};
}  // namespace

LOGOS_TEST(discover_and_read_a_position_on_an_account_with_another_actor) {
    Fixture f;
    const auto info = f.module.programInfo();
    LOGOS_ASSERT_EQ(info.at("status"), json("ok"));
    LOGOS_ASSERT(info.at("engineIdHex") != info.at("stablecoinDefinitionIdHex"));
    LOGOS_ASSERT(f.modules.lez_core.reads.empty());
    f.state(OWNER, TOKEN, "01");
    const auto absent = f.module.positionAccount(f.position());
    LOGOS_ASSERT_EQ(absent.at("error"), json("not_found"));
    LOGOS_ASSERT_EQ(absent.at("position").at("positionIdHex"), json(OWNER));
    // Position tag, token program, collateral definition, collateral, debt, pending burn.
    f.state(OWNER, PROGRAM,
            "01" + TOKEN + COLLATERAL + "01000000000000000000000000000000" + std::string(34, '0'));
    auto mixed = json::parse(f.modules.lez_core.accounts.at(OWNER));
    mixed.at("actor_states")
        .insert(mixed.at("actor_states").begin(), json{{"program", TOKEN}, {"data", "01"}});
    f.modules.lez_core.accounts[OWNER] = mixed.dump();
    const auto found = f.module.positionAccount(f.position());
    LOGOS_ASSERT_EQ(found.at("position").at("collateralAmount"), json("1"));
    LOGOS_ASSERT_EQ(f.module.closePosition(f.position()).at("error"), json("position_has_collateral"));
    LOGOS_ASSERT(f.modules.lez_core.submissions.empty());
}

LOGOS_TEST(close_signs_the_owner_and_keeps_the_fee_payer_separate) {
    Fixture f;
    f.state(OWNER, PROGRAM, "01" + TOKEN + COLLATERAL + std::string(66, '0'));
    auto request = f.position();
    request["positionNonce"] = "1";
    LOGOS_ASSERT_EQ(f.module.closePosition(request).at("error"), json("bad_request"));
    LOGOS_ASSERT(f.modules.lez_core.submissions.empty());
    request.erase("positionNonce");
    LOGOS_ASSERT_EQ(f.module.closePosition(request).at("transactionId"), json(TX));
    const auto& sent = f.modules.lez_core.submissions.at(0);
    LOGOS_ASSERT_EQ(sent.root, 0u);
    LOGOS_ASSERT_EQ(sent.payer, PAYER);
    LOGOS_ASSERT(sent.accounts == std::vector<std::string>{OWNER});
    LOGOS_ASSERT(sent.programs == std::vector<std::string>{PROGRAM});
    LOGOS_ASSERT(sent.grants == std::vector<bool>{true});
    LOGOS_ASSERT(sent.message == std::vector<std::uint8_t>{9});
    f.modules.lez_core.reply = R"({"success":false})";
    LOGOS_ASSERT_EQ(f.module.closePosition(request).at("error"), json("wallet_submission_failed"));
}

LOGOS_TEST(an_embedded_wallet_never_retries_against_an_unrelated_configured_network) {
    Fixture f;
    ScopedEnvironment endpoint("STABLECOIN_SEQUENCER_RPC_URL", nullptr);
    auto& wallet = f.modules.lez_core;
    wallet.accounts[OWNER] = "";
    wallet.local_sequencer = true;
    LOGOS_ASSERT_EQ(f.module.positionAccount(f.position()).at("error"), json("account_read_failed"));
    LOGOS_ASSERT_EQ(wallet.local_handle_checks, 1);
    LOGOS_ASSERT_EQ(wallet.sequencer_address_reads, 0);

    // No local handle exists during startup, after a failed start, or in RPC-only mode.
    wallet.local_sequencer = false;
    LOGOS_ASSERT_EQ(f.module.positionAccount(f.position()).at("error"), json("account_read_failed"));
    LOGOS_ASSERT_EQ(wallet.sequencer_address_reads, 1);
}

LOGOS_TEST(only_a_zero_wallet_balance_allows_an_absence_check) {
    Fixture f;
    ScopedEnvironment endpoint("STABLECOIN_SEQUENCER_RPC_URL", nullptr);
    auto& wallet = f.modules.lez_core;
    wallet.accounts[OWNER] = "";
    for (const auto* balance : {"", "1"}) {
        wallet.balance = balance;
        LOGOS_ASSERT_EQ(f.module.positionAccount(f.position()).at("error"), json("account_read_failed"));
    }
    LOGOS_ASSERT_EQ(wallet.local_handle_checks, 0);
    LOGOS_ASSERT_EQ(wallet.sequencer_address_reads, 0);

    // A configured endpoint takes priority even when both local status checks would fail.
    ScopedEnvironment explicit_endpoint("STABLECOIN_SEQUENCER_RPC_URL", "invalid-url");
    wallet.balance = "0";
    LOGOS_ASSERT_EQ(f.module.positionAccount(f.position()).at("error"), json("account_read_failed"));
    LOGOS_ASSERT_EQ(wallet.local_handle_checks, 0);
    LOGOS_ASSERT_EQ(wallet.sequencer_address_reads, 0);
}

LOGOS_TEST(initialize_signs_both_header_actors_and_validates_the_bound_token) {
    Fixture f;
    // TokenState::Definition, empty name, zero supply, no authority.
    f.state(COLLATERAL, TOKEN, "00" + std::string(42, '0'));
    const std::string one = "1000000000000000000000000000";
    const LogosMap request = {{"adminId", OWNER},
                              {"freezeAuthorityId", OWNER},
                              {"feePayerId", PAYER},
                              {"tokenProgramId", TOKEN},
                              {"collateralDefinitionId", COLLATERAL},
                              {"marketPriceOracleId", std::string(64, '6')},
                              {"marketPriceOracleProgramId", std::string(64, '7')},
                              {"initialStabilityFeePerMillisecond", one},
                              {"initialControllerProportionalGain", "1"},
                              {"initialControllerIntegralGain", "0"},
                              {"initialMinimumCollateralizationRatio", "1500000000000000000000000000"},
                              {"minimumMillisecondsBetweenRateUpdates", "1"},
                              {"maximumOraclePriceAgeMilliseconds", "1000"},
                              {"initialRedemptionPrice", one},
                              {"stablecoinName", "Stable"},
                              {"minimumDebtAmount", "1"},
                              {"debtCeiling", "1000000"}};
    LOGOS_ASSERT_EQ(f.module.initializeProgram(request).at("transactionId"), json(TX));
    const auto& sent = f.modules.lez_core.submissions.at(0);
    LOGOS_ASSERT_EQ(sent.accounts.at(0), PROGRAM);
    LOGOS_ASSERT_EQ(sent.accounts.at(1), PROGRAM);
    LOGOS_ASSERT_EQ(sent.programs.at(0), PROGRAM);
    LOGOS_ASSERT_EQ(sent.programs.at(1), TOKEN);
    LOGOS_ASSERT(sent.grants == std::vector<bool>({true, true, false, false, false, false}));
    f.state(COLLATERAL, OWNER, "00" + std::string(42, '0'));
    LOGOS_ASSERT_EQ(f.module.initializeProgram(request).at("error"),
                    json("invalid_collateral_definition"));
    f.modules.lez_core.accounts[COLLATERAL] = "";
    LOGOS_ASSERT_EQ(f.module.initializeProgram(request).at("error"), json("account_read_failed"));
    LOGOS_ASSERT_EQ(f.modules.lez_core.submissions.size(), 1u);
}

LOGOS_TEST(maintenance_reads_the_engine_and_oracle_and_grants_no_wallet_actor) {
    Fixture f;
    const std::string engine = f.seedEngine();
    const auto params = f.module.protocolParameters();
    LOGOS_ASSERT_EQ(params.at("protocolParameters").at("marketPriceOracleIdHex"), json(ORACLE));
    f.modules.lez_core.reads.clear();
    LOGOS_ASSERT_EQ(f.module.refreshGlobals("", PAYER).at("transactionId"), json(TX));
    LOGOS_ASSERT(f.modules.lez_core.reads == std::vector<std::string>({engine, ORACLE}));
    const auto& tx = f.modules.lez_core.submissions.at(0);
    LOGOS_ASSERT_EQ(tx.accounts.at(tx.root), engine);
    LOGOS_ASSERT_EQ(tx.payer, PAYER);
    LOGOS_ASSERT(tx.grants == std::vector<bool>(4, false));
    LOGOS_ASSERT(std::find(tx.accounts.begin(), tx.accounts.end(), ORACLE) == tx.accounts.end());
    f.modules.lez_core.accounts[ORACLE] = "";
    LOGOS_ASSERT_EQ(f.module.refreshGlobals("", PAYER).at("error"), json("account_read_failed"));
    LOGOS_ASSERT_EQ(f.modules.lez_core.submissions.size(), 1u);
}

LOGOS_TEST(only_the_host_can_identify_twap_storage_for_binding_and_refresh) {
    Fixture f;
    f.seedEngine();
    const std::string producer(64, '7');
    // TWAP Price encoding for a different pair. A custom producer may use these same bytes.
    f.state(ORACLE, producer, "02" + OWNER + COLLATERAL + std::string(144, '0'));
    LogosMap request = {{"adminId", OWNER}, {"feePayerId", PAYER}, {"newOracleId", ORACLE},
                        {"newOracleProgramId", producer}, {"twapOracleProgramId", producer}};
    LOGOS_ASSERT_EQ(f.module.setMarketPriceOracle(request).at("transactionId"), json(TX));
    LOGOS_ASSERT_EQ(f.module.refreshGlobals("", PAYER).at("transactionId"), json(TX));
    const auto& custom = f.modules.lez_core.submissions.back().accounts;
    LOGOS_ASSERT(std::find(custom.begin(), custom.end(), ORACLE) != custom.end());

    const std::string base58 = "93MB2qRDNVLxbmmPuYpLdAqn3u2x9ZhaVZK5wELHueP8";
    f.modules.lez_core.base58_ids[base58] = producer;
    request["twapOracleProgramId"] = TOKEN;
    for (const auto& configured : {producer, base58}) {
        ScopedEnvironment twap("TWAP_ORACLE_PROGRAM_ID", configured.c_str());
        LOGOS_ASSERT_EQ(f.module.setMarketPriceOracle(request).at("error"), json("oracle_asset_mismatch"));
        LOGOS_ASSERT_EQ(f.module.refreshGlobals("", PAYER).at("transactionId"), json(TX));
        const auto& known = f.modules.lez_core.submissions.back().accounts;
        LOGOS_ASSERT(std::find(known.begin(), known.end(), ORACLE) == known.end());
    }
}

LOGOS_TEST(zero_withdrawal_uses_only_the_owner_and_engine) {
    Fixture f;
    const auto engine = f.seedEngine();
    const std::string one = "01000000000000000000000000000000";
    f.state(OWNER, PROGRAM, "01" + TOKEN + COLLATERAL + one + one + "00");
    const std::string destination(64, '8');
    f.modules.lez_core.accounts[destination] = "";  // Wallet cannot read the destination.
    auto request = f.position();
    request["userCollateralHoldingId"] = destination;
    std::vector<std::uint8_t> expected_message{6};  // WithdrawCollateral { to, amount }
    expected_message.insert(expected_message.end(), 32, 0x88);
    expected_message.insert(expected_message.end(), 16, 0);

    for (const auto& zero : {json(0), json("000")}) {
        request["amount"] = zero;
        f.modules.lez_core.reads.clear();
        LOGOS_ASSERT_EQ(f.module.withdrawCollateral(request).at("transactionId"), json(TX));
        const std::vector<std::string> expected_reads{engine, OWNER};
        LOGOS_ASSERT(std::is_permutation(f.modules.lez_core.reads.begin(), f.modules.lez_core.reads.end(),
                                         expected_reads.begin(), expected_reads.end()));
        const auto& sent = f.modules.lez_core.submissions.back();
        LOGOS_ASSERT_EQ(sent.root, 0u);
        LOGOS_ASSERT_EQ(sent.payer, PAYER);
        LOGOS_ASSERT(sent.accounts == std::vector<std::string>({OWNER, engine}));
        LOGOS_ASSERT(sent.programs == std::vector<std::string>({PROGRAM, PROGRAM}));
        LOGOS_ASSERT(sent.grants == std::vector<bool>({true, false}));
        LOGOS_ASSERT(sent.message == expected_message);
    }

    request["amount"] = "1";
    LOGOS_ASSERT_EQ(f.module.withdrawCollateral(request).at("error"), json("invalid_position_vault"));
    LOGOS_ASSERT_EQ(f.modules.lez_core.submissions.size(), 2u);
}

LOGOS_TEST(unsigned_withdrawals_use_the_same_token_accounts_as_decimal_strings) {
    Fixture f;
    f.seedEngine();
    const std::string destination(64, '8');
    const std::string zero(32, '0');
    const std::string balance = std::string(16, 'f') + std::string(16, '0');
    f.state(OWNER, PROGRAM, "01" + TOKEN + COLLATERAL + balance + zero + "00");
    const std::string vault = f.module.positionAccount(f.position()).at("position").at("vaultIdHex");
    f.state(vault, TOKEN, "01" + COLLATERAL + balance);
    f.state(destination, TOKEN, "01" + COLLATERAL + zero);
    auto request = f.position();
    request["userCollateralHoldingId"] = destination;
    for (const auto amount : {std::uint64_t{1} << 63, UINT64_MAX}) {
        request["amount"] = amount;
        LOGOS_ASSERT_EQ(f.module.withdrawCollateral(request).at("transactionId"), json(TX));
        const auto numeric = f.modules.lez_core.submissions.back();
        request["amount"] = std::to_string(amount);
        LOGOS_ASSERT_EQ(f.module.withdrawCollateral(request).at("transactionId"), json(TX));
        const auto& decimal = f.modules.lez_core.submissions.back();
        LOGOS_ASSERT(numeric.message == decimal.message);
        LOGOS_ASSERT(numeric.accounts == decimal.accounts);
    }
}
