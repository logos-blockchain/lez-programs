#pragma once

#include "logos_sdk.h"
#include "mocks/mock_nft_ffi.h"
#include "nft_module_impl.h"

#include <cstdlib>
#include <optional>
#include <string>
#include <vector>

#include <logos_test.h>
#include <nlohmann/json.hpp>

namespace nft_test {
using json = nlohmann::json;

inline const std::string PROGRAM(64, '1');
inline const std::string DEFINITION(64, '2');
inline const std::string MASTER(64, '3');
inline const std::string HOLDING(64, '4');
inline const std::string RECIPIENT(64, '5');
inline const std::string PAYER(64, '6');
inline const std::string OTHER_DEFINITION(64, '7');
inline const std::string IMAGE_ID = std::string(62, 'a') + "0f";
inline constexpr const char* TX = "test-transaction";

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

// Some NFT state; the FFI mock decides what it decodes to.
inline std::string nftAccount() { return accountReply(PROGRAM, "0102"); }

// The loader's actor state on a program's header account.
inline std::string headerReply(const std::string& image_id, bool immutable) {
    return accountReply(loaderId(),
                        "00" + image_id + std::string(64, 'c') + (immutable ? "01" : "00"));
}

inline json status(const std::string& id, const std::string& state,
                   const std::string& definition = DEFINITION, bool holds_nothing = false) {
    json result = {{"accountIdHex", id}, {"state", state}};
    if (state != "empty" && state != "definition") {
        result["definitionIdHex"] = definition;
        result["holdsNothing"] = holds_nothing;
    }
    return result;
}

// A plan as nft_ffi returns it: every mention the NFT program's actor, the first the root.
inline json plan(const std::vector<std::string>& accounts, const std::vector<bool>& signers) {
    return {{"programId", PROGRAM},
            {"accountIds", accounts},
            {"rootMention", 0},
            {"signingRequirements", signers},
            {"actorPrograms", std::vector<std::string>(accounts.size(), PROGRAM)},
            {"message", {3, 1, 2}}};
}

inline json walletAccount(const std::string& id, bool is_public = true) {
    return {{"account_id", id}, {"is_public", is_public}};
}

struct Fixture {
    ScopedEnv program_env{"NFT_PROGRAM_ID", PROGRAM.c_str()};
    ScopedEnv binary_env{"NFT_PROGRAM_BIN", nullptr};
    LogosModules modules;
    NftModuleImpl module;

    Fixture() {
        ffi::reset();
        module._logosCoreSetLogosModulesPtr_(&modules);
    }

    TestLezCore& lez() { return modules.lez_core; }

    // An account the wallet holds the key of.
    void own(const std::string& id) { lez().inventory.push_back(walletAccount(id)); }

    // `id` carries NFT state that nft_account_status reports as `value`.
    void nft(const std::string& id, const json& value) {
        lez().accounts[id] = nftAccount();
        ffi::successFor("nft_account_status", id, value);
    }
};

inline void assertError(const json& result, const char* error) {
    LOGOS_ASSERT_EQ(result.at("status"), json("error"));
    LOGOS_ASSERT_EQ(result.at("error"), json(error));
}

inline void assertOk(const json& result) {
    LOGOS_ASSERT_EQ(result.at("status"), json("ok"));
    LOGOS_ASSERT_EQ(result.at("error"), json(""));
}
}  // namespace nft_test
