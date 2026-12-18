#include "oracle_transaction.h"

#include <algorithm>
#include <cstdint>
#include <limits>
#include <set>
#include <utility>

#include <nlohmann/json.hpp>

namespace oracle_module::detail {

namespace {

bool isLowerHexId(const std::string& value) {
    return value.size() == 64
        && std::all_of(value.begin(), value.end(), [](char c) {
               return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f');
           })
        && std::any_of(value.begin(), value.end(), [](char c) { return c != '0'; });
}

bool stringArray(const nlohmann::json& plan, const char* key, std::vector<std::string>& out) {
    const auto it = plan.find(key);
    if (it == plan.end() || !it->is_array()) return false;
    out.clear();
    for (const auto& item : *it) {
        if (!item.is_string()) return false;
        out.push_back(item.get<std::string>());
    }
    return true;
}

}  // namespace

std::vector<std::uint8_t> jsonMessageBytes(const nlohmann::json& input) {
    std::vector<std::uint8_t> result;
    if (!input.is_array()) return result;
    result.reserve(input.size());
    for (const auto& item : input) {
        if (!item.is_number_unsigned() && !item.is_number_integer()) return {};
        const std::int64_t raw = item.get<std::int64_t>();
        if (raw < 0 || raw > std::numeric_limits<std::uint8_t>::max()) return {};
        result.push_back(static_cast<std::uint8_t>(raw));
    }
    return result;
}

bool parseTransactionPlan(const nlohmann::json& plan,
                          const std::string& program_id_hex,
                          TransactionPlan& out) {
    if (!plan.is_object() || !isLowerHexId(program_id_hex)) return false;
    const auto program = plan.find("programId");
    if (program == plan.end() || !program->is_string()
        || program->get<std::string>() != program_id_hex) {
        return false;
    }

    TransactionPlan parsed;
    if (!stringArray(plan, "accountIds", parsed.accountIds)
        || !stringArray(plan, "actorPrograms", parsed.actorPrograms)) {
        return false;
    }
    const auto signers = plan.find("signingRequirements");
    if (signers == plan.end() || !signers->is_array()) return false;
    for (const auto& item : *signers) {
        if (!item.is_boolean()) return false;
        parsed.signingRequirements.push_back(item.get<bool>());
    }
    const auto root = plan.find("rootMention");
    // Any non-negative integer: JSON parsing yields unsigned, a C++ literal signed.
    if (root == plan.end() || !root->is_number_integer()
        || (!root->is_number_unsigned() && root->get<std::int64_t>() < 0)) {
        return false;
    }
    parsed.rootMention = root->get<std::uint64_t>();
    const auto message = plan.find("message");
    if (message == plan.end()) return false;
    parsed.message = jsonMessageBytes(*message);

    const std::size_t count = parsed.accountIds.size();
    if (count == 0 || parsed.signingRequirements.size() != count
        || parsed.actorPrograms.size() != count || parsed.rootMention >= count
        || parsed.message.empty()) {
        return false;
    }
    if (!std::all_of(parsed.accountIds.begin(), parsed.accountIds.end(), isLowerHexId)
        || std::set<std::string>(parsed.accountIds.begin(), parsed.accountIds.end()).size()
            != count) {
        return false;
    }
    // The root is the oracle's actor; the others are the oracle's or the clock's, which every
    // oracle operation but a creation reads.
    if (!std::all_of(parsed.actorPrograms.begin(), parsed.actorPrograms.end(), isLowerHexId)
        || parsed.actorPrograms[parsed.rootMention] != program_id_hex) {
        return false;
    }

    out = std::move(parsed);
    return true;
}

bool payerAllowed(const TransactionPlan& plan, const std::string& payer_hex) {
    if (!isLowerHexId(payer_hex)) return false;
    for (std::size_t i = 0; i < plan.accountIds.size(); ++i) {
        if (plan.accountIds[i] == payer_hex && !plan.signingRequirements[i]) return false;
    }
    return true;
}

}  // namespace oracle_module::detail
