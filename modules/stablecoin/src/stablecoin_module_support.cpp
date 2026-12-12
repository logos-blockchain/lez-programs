#include "stablecoin_module_support.h"

#include <algorithm>
#include <cctype>
#include <cstdint>
#include <limits>
#include <set>
#include <string>

#include <nlohmann/json.hpp>

namespace stablecoin_module::detail {
namespace {

using json = nlohmann::json;

int hexValue(char value) {
    if (value >= '0' && value <= '9') return value - '0';
    if (value >= 'a' && value <= 'f') return value - 'a' + 10;
    if (value >= 'A' && value <= 'F') return value - 'A' + 10;
    return -1;
}

bool isHexLength(const std::string& value, std::size_t length) {
    return value.size() == length
        && std::all_of(value.begin(), value.end(), [](char character) {
               return hexValue(character) >= 0;
           });
}

bool isEvenHex(const std::string& value) {
    return value.size() % 2 == 0
        && std::all_of(value.begin(), value.end(), [](char character) {
               return hexValue(character) >= 0;
           });
}

std::string lowercase(std::string value) {
    std::transform(value.begin(), value.end(), value.begin(), [](unsigned char character) {
        return static_cast<char>(std::tolower(character));
    });
    return value;
}

std::string trim(const std::string& value) {
    std::size_t begin = 0;
    std::size_t end = value.size();
    while (begin < end && std::isspace(static_cast<unsigned char>(value[begin]))) ++begin;
    while (end > begin && std::isspace(static_cast<unsigned char>(value[end - 1]))) --end;
    return value.substr(begin, end - begin);
}

bool isZeroId(const std::string& value) {
    return value.size() == 64
        && std::all_of(value.begin(), value.end(), [](char character) {
               return character == '0';
           });
}

std::string jsonString(const json& object, const char* key) {
    const auto field = object.find(key);
    return field != object.end() && field->is_string()
        ? field->get<std::string>()
        : std::string();
}

}  // namespace

std::string normalizeAccountId(const std::string& value,
                               const Base58Decoder& base58_decoder) {
    std::string normalized = trim(value);
    if (isHexLength(normalized, 64)) {
        normalized = lowercase(std::move(normalized));
        return isZeroId(normalized) ? std::string() : normalized;
    }
    if (normalized.empty()) return {};

    normalized = lowercase(base58_decoder(normalized));
    return isValidAccountIdHex(normalized)
        ? normalized
        : std::string();
}

bool isValidAccountIdHex(const std::string& value) {
    return isHexLength(value, 64) && !isZeroId(value);
}

nlohmann::json publicAccountRead(const std::string& account_id,
                                 const std::string& raw_response) {
    json read = {{"id", account_id}, {"status", "backend_error"}};
    if (raw_response.empty()) return read;

    const json account = json::parse(raw_response, nullptr, false);
    const auto nonce = jsonString(account, "nonce");
    if (!account.is_object() || nonce.empty() || nonce.find_first_not_of("0123456789") != std::string::npos)
        return read;
    const auto states = account.find("actor_states");
    if (states == account.end() || !states->is_array()) return read;
    std::set<std::string> programs;
    for (const auto& state : *states) {
        const auto program = jsonString(state, "program");
        if (!isHexLength(program, 64) || lowercase(program) != program
            || !programs.insert(program).second || !state.contains("data")
            || !state.at("data").is_string() || !isEvenHex(jsonString(state, "data"))) return read;
    }
    read["status"] = "ok";
    read["account"] = account;
    // A structured wallet reply always represents an existing account. The RPC
    // fallback marks an explicit null separately from a present, empty account.
    if (!account.contains("exists")) read["account"]["exists"] = true;
    return read;
}

std::vector<std::uint8_t> messageBytes(const nlohmann::json& input) {
    std::vector<std::uint8_t> result;
    if (!input.is_array()) return result;
    result.reserve(input.size());
    for (const auto& item : input) {
        if (!item.is_number_unsigned() && !item.is_number_integer()) return {};
        std::int64_t raw = item.get<std::int64_t>();
        if (raw < 0 || raw > std::numeric_limits<std::uint8_t>::max()) return {};
        result.push_back(static_cast<std::uint8_t>(raw));
    }
    return result;
}

std::string stableFfiError(const std::string& error) {
    static const std::set<std::string> stable = {
        "account_read_failed",
        "admin_mismatch",
        "already_initialized",
        "backend_error",
        "bad_request",
        "collateral_amount_overflow",
        "collateralization_ratio_out_of_band",
        "config_missing",
        "controller_gains_out_of_band",
        "debt_below_minimum",
        "debt_ceiling_exceeded",
        "debt_pricing_arithmetic_error",
        "freeze_authority_mismatch",
        "health_arithmetic_overflow",
        "health_projection_overflow",
        "insufficient_collateral_balance",
        "insufficient_stablecoin_balance",
        "insufficient_vault_balance",
        "invalid_account_id",
        "invalid_clock",
        "invalid_collateral_definition",
        "invalid_debt_limits",
        "invalid_engine_data",
        "invalid_market_price_oracle",
        "invalid_numeric_value",
        "invalid_position_data",
        "invalid_position_vault",
        "invalid_program_binary",
        "invalid_stablecoin_definition",
        "invalid_stablecoin_mint_authority",
        "invalid_stablecoin_name",
        "invalid_user_collateral_holding",
        "invalid_user_stablecoin_holding",
        "normalized_debt_overflow",
        "not_initialized",
        "oracle_asset_mismatch",
        "oracle_future",
        "oracle_price_zero",
        "oracle_stale",
        "oracle_unavailable",
        "position_has_collateral",
        "position_has_debt",
        "position_not_found",
        "position_undercollateralized",
        "program_binary_mismatch",
        "program_header_unavailable",
        "protocol_frozen",
        "rate_update_too_soon",
        "redemption_price_out_of_band",
        "redemption_price_zero",
        "repayment_arithmetic_error",
        "stability_fee_arithmetic_error",
        "stability_fee_out_of_band",
        "stablecoin_balance_overflow",
        "stablecoin_supply_overflow",
        "timing_parameters_out_of_band",
        "total_debt_arithmetic_error",
        "withdraw_amount_exceeds_collateral",
    };
    return stable.find(error) == stable.end() ? std::string("backend_error") : error;
}

std::string transactionId(const std::string& raw_response) {
    const json reply = json::parse(raw_response, nullptr, false);
    if (!reply.is_object()) return {};
    const auto success = reply.find("success");
    if (success == reply.end() || !success->is_boolean() || !success->get<bool>()) return {};
    std::string transaction_id = lowercase(jsonString(reply, "tx_hash"));
    return isHexLength(transaction_id, 64) ? transaction_id : std::string();
}

}  // namespace stablecoin_module::detail
