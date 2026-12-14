#pragma once

#include <cstdint>
#include <string>
#include <vector>

#include <nlohmann/json_fwd.hpp>

namespace token_module::detail {

// The arguments of lez_core's send_generic_public_transaction, from a token_ffi plan.
// Every mention is an actor (account, program); `rootMention` indexes the one the
// message goes to.
struct TransactionPlan {
    std::vector<std::string> accountIds;
    std::uint64_t rootMention = 0;
    std::vector<bool> signingRequirements;
    std::vector<std::uint8_t> message;
    std::vector<std::string> actorPrograms;
};

// Decodes a plan's `message` array (one number per byte) into the byte string the
// wallet module takes. Returns {} on any non-array input or an element that is
// negative, fractional, or exceeds a byte.
std::vector<std::uint8_t> jsonMessageBytes(const nlohmann::json& input);

// Reads a token_ffi plan into `out`. False unless the plan is for `program_id_hex`
// (lowercase), names at least one distinct, non-zero lowercase account id, has one
// signing flag and one actor program per account, every actor program is
// `program_id_hex`, the root is one of the accounts, and the message is non-empty.
bool parseTransactionPlan(const nlohmann::json& plan,
                          const std::string& program_id_hex,
                          TransactionPlan& out);

// Whether `payer_hex` may pay for `plan`: any signer, or a wallet account outside
// the plan (it co-signs), but never a mention that does not sign.
bool payerAllowed(const TransactionPlan& plan, const std::string& payer_hex);

}  // namespace token_module::detail
