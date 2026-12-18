#include "oracle_account_read.h"

#include <algorithm>
#include <cctype>

#include <nlohmann/json.hpp>

namespace oracle_module::detail {

namespace {

std::string lowercase(std::string value) {
    std::transform(value.begin(), value.end(), value.begin(), [](unsigned char c) {
        return static_cast<char>(std::tolower(c));
    });
    return value;
}

bool isHex(const std::string& value) {
    return std::all_of(value.begin(), value.end(), [](unsigned char c) {
        return std::isxdigit(c) != 0;
    });
}

bool isDecimal(const std::string& value) {
    return !value.empty() && std::all_of(value.begin(), value.end(), [](unsigned char c) {
        return std::isdigit(c) != 0;
    });
}

}  // namespace

bool parseLezAccount(const std::string& raw, nlohmann::json& account) {
    const nlohmann::json parsed = nlohmann::json::parse(raw, nullptr, false);
    if (!parsed.is_object()) return false;

    const auto nonce = parsed.find("nonce");
    if (nonce == parsed.end() || !nonce->is_string() || !isDecimal(nonce->get<std::string>())) {
        return false;
    }
    const auto states = parsed.find("actor_states");
    if (states == parsed.end() || !states->is_array()) return false;

    nlohmann::json actor_states = nlohmann::json::array();
    for (const auto& entry : *states) {
        if (!entry.is_object()) return false;
        const auto program = entry.find("program");
        const auto data = entry.find("data");
        if (program == entry.end() || !program->is_string() || data == entry.end()
            || !data->is_string()) {
            return false;
        }
        const std::string program_hex = lowercase(program->get<std::string>());
        const std::string data_hex = lowercase(data->get<std::string>());
        if (program_hex.size() != 64 || !isHex(program_hex) || data_hex.size() % 2 != 0
            || !isHex(data_hex)) {
            return false;
        }
        actor_states.push_back({{"program", program_hex}, {"data", data_hex}});
    }

    account = {{"nonce", nonce->get<std::string>()}, {"actor_states", std::move(actor_states)}};
    return true;
}

std::string actorStateHex(const nlohmann::json& account, const std::string& program_hex) {
    const auto states = account.find("actor_states");
    if (states == account.end() || !states->is_array()) return {};
    const std::string wanted = lowercase(program_hex);
    for (const auto& entry : *states) {
        if (entry.is_object() && entry.value("program", std::string()) == wanted) {
            return entry.value("data", std::string());
        }
    }
    return {};
}

}  // namespace oracle_module::detail
