#include "oracle_account_read.h"

#include <string>

#include <logos_test.h>
#include <nlohmann/json.hpp>

using oracle_module::detail::actorStateHex;
using oracle_module::detail::parseLezAccount;
using oracle_module::detail::PROGRAM_LOADER_ID_HEX;

namespace {

const std::string ORACLE = std::string(64, 'a');

bool parses(const nlohmann::json& raw) {
    nlohmann::json account;
    return parseLezAccount(raw.dump(), account);
}

}  // namespace

LOGOS_TEST(account_read_keeps_nonce_and_lowercases_actor_states) {
    const nlohmann::json raw = {
        {"nonce", "340282366920938463463374607431768211455"},
        {"actor_states",
         {{{"program", std::string(64, 'A')}, {"data", "0A0b"}},
          {{"program", PROGRAM_LOADER_ID_HEX}, {"data", ""}}}},
    };
    nlohmann::json account;
    LOGOS_ASSERT_TRUE(parseLezAccount(raw.dump(), account));
    LOGOS_ASSERT_EQ(account["nonce"].get<std::string>(),
                    std::string("340282366920938463463374607431768211455"));
    LOGOS_ASSERT_EQ(account["actor_states"].size(), std::size_t{2});
    LOGOS_ASSERT_EQ(account["actor_states"][0]["program"].get<std::string>(), ORACLE);
    LOGOS_ASSERT_EQ(account["actor_states"][0]["data"].get<std::string>(), std::string("0a0b"));
}

LOGOS_TEST(account_read_accepts_an_account_without_actor_states) {
    LOGOS_ASSERT_TRUE(parses({{"nonce", "0"}, {"actor_states", nlohmann::json::array()}}));
}

// The v0.2.x account shape must not pass for the new one.
LOGOS_TEST(account_read_rejects_the_old_shape_and_malformed_fields) {
    LOGOS_ASSERT_FALSE(parses({{"program_owner", ORACLE},
                               {"balance", std::string(32, '0')},
                               {"nonce", std::string(32, '0')},
                               {"data", ""}}));
    LOGOS_ASSERT_FALSE(parses({{"nonce", "0"}}));
    LOGOS_ASSERT_FALSE(parses({{"nonce", 0}, {"actor_states", nlohmann::json::array()}}));
    LOGOS_ASSERT_FALSE(parses({{"nonce", "-1"}, {"actor_states", nlohmann::json::array()}}));
    LOGOS_ASSERT_FALSE(parses({{"nonce", ""}, {"actor_states", nlohmann::json::array()}}));

    const auto with_entry = [](const nlohmann::json& entry) {
        return nlohmann::json{{"nonce", "0"}, {"actor_states", {entry}}};
    };
    LOGOS_ASSERT_FALSE(parses(with_entry({{"program", ORACLE.substr(2)}, {"data", ""}})));
    LOGOS_ASSERT_FALSE(parses(with_entry({{"program", std::string(64, 'z')}, {"data", ""}})));
    LOGOS_ASSERT_FALSE(parses(with_entry({{"program", ORACLE}, {"data", "abc"}})));
    LOGOS_ASSERT_FALSE(parses(with_entry({{"program", ORACLE}, {"data", "zz"}})));
    LOGOS_ASSERT_FALSE(parses(with_entry({{"program", ORACLE}})));
    LOGOS_ASSERT_FALSE(parses(with_entry("not an object")));

    nlohmann::json account;
    LOGOS_ASSERT_FALSE(parseLezAccount("not json", account));
    LOGOS_ASSERT_FALSE(parseLezAccount("", account));
}

LOGOS_TEST(actor_state_picks_one_programs_entry) {
    nlohmann::json account;
    LOGOS_ASSERT_TRUE(parseLezAccount(
        nlohmann::json{
            {"nonce", "1"},
            {"actor_states",
             {{{"program", ORACLE}, {"data", "01"}},
              {{"program", PROGRAM_LOADER_ID_HEX}, {"data", "00ff"}}}},
        }.dump(),
        account));
    LOGOS_ASSERT_EQ(actorStateHex(account, PROGRAM_LOADER_ID_HEX), std::string("00ff"));
    LOGOS_ASSERT_EQ(actorStateHex(account, std::string(64, 'A')), std::string("01"));
    LOGOS_ASSERT_EQ(actorStateHex(account, std::string(64, 'b')), std::string());
    LOGOS_ASSERT_EQ(actorStateHex(nlohmann::json::object(), ORACLE), std::string());
}
