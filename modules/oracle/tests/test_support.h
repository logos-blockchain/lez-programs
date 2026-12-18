#pragma once

#include "logos_sdk.h"
#include "mocks/mock_oracle_ffi.h"
#include "oracle_module_impl.h"

#include <cstdlib>
#include <optional>
#include <string>
#include <vector>

#include <logos_test.h>
#include <nlohmann/json.hpp>

namespace oracle_test {
using json = nlohmann::json;

inline const std::string PROGRAM(64, '1');
inline const std::string SOURCE(64, '2');
inline const std::string OBSERVATIONS(64, '3');
inline const std::string PRICE(64, '4');
inline const std::string PAYER(64, '5');
inline const std::string AMM(64, '6');
inline const std::string BASE(64, '7');
inline const std::string QUOTE(64, '8');
inline const std::string CLOCK_ACCOUNT(64, 'c');
inline const std::string CLOCK_PROGRAM(64, 'd');
inline const std::string IMAGE_ID = std::string(62, 'a') + "0f";
inline constexpr const char* TX = "test-transaction";
inline constexpr const char* WINDOW = "2048000";

// LEZ's program loader, whose actor state on a header account is the program header.
inline std::string loaderId() {
    std::string id;
    for (int i = 0; i < 32; ++i) id += "fe";
    return id;
}

class ScopedEnv {
public:
    ScopedEnv(const char* key, const char* value) : key_(key) {
        if (const char* old = std::getenv(key)) old_ = old;
        if (value != nullptr) {
            setenv(key, value, 1);
        } else {
            unsetenv(key);
        }
    }
    ~ScopedEnv() {
        if (old_) {
            setenv(key_.c_str(), old_->c_str(), 1);
        } else {
            unsetenv(key_.c_str());
        }
    }
    ScopedEnv(const ScopedEnv&) = delete;
    ScopedEnv& operator=(const ScopedEnv&) = delete;

private:
    std::string key_;
    std::optional<std::string> old_;
};

// get_account_public's reply for an account with one actor state.
inline std::string accountReply(const std::string& program, const std::string& data) {
    return json{{"nonce", "0"},
                {"actor_states", json::array({{{"program", program}, {"data", data}}})}}
        .dump();
}

// The loader's actor state on a program's header account.
inline std::string headerReply(const std::string& image_id, bool immutable) {
    return accountReply(loaderId(),
                        "00" + image_id + std::string(64, 'c') + (immutable ? "01" : "00"));
}

// feed_addresses' answer for SOURCE as a key: its current tick is its own account.
inline json addresses(bool window = true) {
    json value = {{"currentTickAccountId", "b58:" + SOURCE},
                  {"currentTickAccountIdHex", SOURCE}};
    if (window) {
        value["priceObservationsId"] = "b58:" + OBSERVATIONS;
        value["priceObservationsIdHex"] = OBSERVATIONS;
        value["priceAccountId"] = "b58:" + PRICE;
        value["priceAccountIdHex"] = PRICE;
    }
    return value;
}

// A plan as oracle_ffi returns it: SOURCE's current tick at the root, then the clock.
inline json plan(bool source_signs) {
    return {{"plan",
             {{"programId", PROGRAM},
              {"accountIds", {SOURCE, CLOCK_ACCOUNT}},
              {"rootMention", 0},
              {"signingRequirements", {source_signs, false}},
              {"actorPrograms", {PROGRAM, CLOCK_PROGRAM}},
              {"message", {3, 1, 2}}}},
            {"addresses", addresses(false)}};
}

inline json walletAccount(const std::string& id, bool is_public = true) {
    return {{"account_id", id}, {"is_public", is_public}};
}

struct Fixture {
    ScopedEnv program_env{"TWAP_ORACLE_PROGRAM_ID", PROGRAM.c_str()};
    ScopedEnv binary_env{"TWAP_ORACLE_PROGRAM_BIN", nullptr};
    LogosModules modules;
    OracleModuleImpl module;

    Fixture() {
        ffi::reset();
        ffi::success("oracle_feed_addresses", addresses());
        module._logosCoreSetLogosModulesPtr_(&modules);
    }

    TestLezCore& lez() { return modules.lez_core; }

    // An account the wallet holds the key of.
    void own(const std::string& id) { lez().inventory.push_back(walletAccount(id)); }
};

inline void assertError(const json& result, const char* error) {
    LOGOS_ASSERT_EQ(result.at("status"), json("error"));
    LOGOS_ASSERT_EQ(result.at("error"), json(error));
}

inline void assertOk(const json& result) {
    LOGOS_ASSERT_EQ(result.at("status"), json("ok"));
    LOGOS_ASSERT_EQ(result.at("error"), json(""));
}
}  // namespace oracle_test
