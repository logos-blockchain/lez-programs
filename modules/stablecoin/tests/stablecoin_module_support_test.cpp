#include "stablecoin_module_support.h"

#include <cstdint>
#include <limits>
#include <string>
#include <vector>

#include <logos_test.h>
#include <nlohmann/json.hpp>

namespace {

std::string repeated(char value, std::size_t count) { return std::string(count, value); }

nlohmann::json validAccount() {
    return {
        {"nonce", "340282366920938463463374607431768211455"},
        {"actor_states", nlohmann::json::array({{{"program", repeated('a', 64)}, {"data", "00ff"}}})},
    };
}

}  // namespace

LOGOS_TEST(account_id_normalization_accepts_hex_and_delegates_base58) {
    const auto decoder = [](const std::string& value) {
        return value == "base58-id" ? repeated('D', 64) : std::string();
    };

    LOGOS_ASSERT_EQ(stablecoin_module::detail::normalizeAccountId(
                        "  AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA  ", decoder),
                    repeated('a', 64));
    LOGOS_ASSERT_EQ(stablecoin_module::detail::normalizeAccountId("base58-id", decoder),
                    repeated('d', 64));
    LOGOS_ASSERT_TRUE(stablecoin_module::detail::normalizeAccountId("invalid", decoder).empty());
    LOGOS_ASSERT_TRUE(stablecoin_module::detail::normalizeAccountId(repeated('0', 64), decoder).empty());
}

LOGOS_TEST(account_id_hex_validation_rejects_zero_and_malformed_values) {
    LOGOS_ASSERT_TRUE(stablecoin_module::detail::isValidAccountIdHex(repeated('A', 64)));
    LOGOS_ASSERT_TRUE(!stablecoin_module::detail::isValidAccountIdHex(repeated('0', 64)));
    LOGOS_ASSERT_TRUE(!stablecoin_module::detail::isValidAccountIdHex(repeated('g', 64)));
    LOGOS_ASSERT_TRUE(!stablecoin_module::detail::isValidAccountIdHex(repeated('1', 63)));
}

LOGOS_TEST(public_account_response_validation_distinguishes_state_and_corruption) {
    const std::string account_id = repeated('1', 64);
    const auto valid = stablecoin_module::detail::publicAccountRead(account_id, validAccount().dump());
    LOGOS_ASSERT_EQ(valid["status"].get<std::string>(), std::string("ok"));
    auto expected = validAccount();
    expected["exists"] = true;
    LOGOS_ASSERT_EQ(valid.at("account"), expected);
    auto missing = validAccount();
    missing["actor_states"] = nlohmann::json::array();
    LOGOS_ASSERT_EQ(
        stablecoin_module::detail::publicAccountRead(account_id, missing.dump()).at("status"),
        nlohmann::json("ok"));
    for (const auto& raw : {std::string(), std::string("{}"), std::string("malformed")}) {
        LOGOS_ASSERT_EQ(stablecoin_module::detail::publicAccountRead(account_id, raw).at("status"),
                        nlohmann::json("backend_error"));
    }
    auto duplicate = validAccount();
    duplicate["actor_states"].push_back(duplicate["actor_states"].at(0));
    LOGOS_ASSERT_EQ(
        stablecoin_module::detail::publicAccountRead(account_id, duplicate.dump()).at("status"),
        nlohmann::json("backend_error"));
    auto malformed = validAccount();
    malformed["nonce"] = "short";
    const auto invalid = stablecoin_module::detail::publicAccountRead(account_id, malformed.dump());
    LOGOS_ASSERT_EQ(invalid["status"].get<std::string>(), std::string("backend_error"));
}

LOGOS_TEST(wallet_submission_response_requires_success_and_full_hash) {
    const std::string hash = repeated('A', 64);
    LOGOS_ASSERT_EQ(stablecoin_module::detail::transactionId(
                        nlohmann::json{{"success", true}, {"tx_hash", hash}}.dump()),
                    repeated('a', 64));
    LOGOS_ASSERT_TRUE(stablecoin_module::detail::transactionId(
                          nlohmann::json{{"success", false}, {"tx_hash", hash}}.dump())
                          .empty());
    LOGOS_ASSERT_TRUE(stablecoin_module::detail::transactionId(
                          nlohmann::json{{"success", true}, {"tx_hash", "short"}}.dump())
                          .empty());
    LOGOS_ASSERT_TRUE(stablecoin_module::detail::transactionId("not-json").empty());
}

LOGOS_TEST(ffi_error_mapping_preserves_only_public_codes) {
    for (const std::string error :
         {"invalid_debt_limits", "debt_below_minimum", "debt_ceiling_exceeded", "invalid_engine_data",
          "program_header_unavailable", "account_read_failed", "redemption_price_out_of_band"}) {
        LOGOS_ASSERT_EQ(stablecoin_module::detail::stableFfiError(error), error);
    }
    LOGOS_ASSERT_EQ(stablecoin_module::detail::stableFfiError("internal parse detail"),
                    std::string("backend_error"));
    LOGOS_ASSERT_EQ(stablecoin_module::detail::stableFfiError(""), std::string("backend_error"));
}

LOGOS_TEST(message_accepts_only_unsigned_byte_values) {
    const nlohmann::json input = nlohmann::json::array(
        {std::uint64_t{0}, std::uint64_t{1}, std::uint64_t{std::numeric_limits<std::uint8_t>::max()}});
    const std::vector<std::uint8_t> expected = {0x00, 0x01, 0xff};
    const auto actual = stablecoin_module::detail::messageBytes(input);
    LOGOS_ASSERT_EQ(actual.size(), expected.size());
    for (std::size_t index = 0; index < expected.size(); ++index) {
        LOGOS_ASSERT_EQ(actual[index], expected[index]);
    }

    LOGOS_ASSERT_TRUE(
        stablecoin_module::detail::messageBytes(nlohmann::json::array({std::int64_t{-1}})).empty());
    LOGOS_ASSERT_TRUE(stablecoin_module::detail::messageBytes(nlohmann::json::array({1.5})).empty());
    LOGOS_ASSERT_TRUE(
        stablecoin_module::detail::messageBytes(nlohmann::json::array({std::uint64_t{256}})).empty());
}
