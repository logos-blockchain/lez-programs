#pragma once

#include <cstdint>
#include <functional>
#include <string>
#include <vector>

#include <nlohmann/json_fwd.hpp>

namespace stablecoin_module::detail {

using Base58Decoder = std::function<std::string(const std::string&)>;

// Accepts a 32-byte hex or base58 account ID and returns lowercase hex. Empty
// means invalid, zero, or rejected by the supplied base58 decoder.
std::string normalizeAccountId(const std::string& value,
                               const Base58Decoder& base58_decoder);

// Accepts only a nonzero 32-byte hexadecimal account ID.
bool isValidAccountIdHex(const std::string& value);

// Validates the wallet module's public-account response and converts it to the
// stablecoin_ffi AccountRead shape. A valid account can have zero actor states.
// A failed or malformed reply carries backend_error.
nlohmann::json publicAccountRead(const std::string& account_id,
                                 const std::string& raw_response);

// Validates the plan's Borsh message bytes for wallet submission.
std::vector<std::uint8_t> messageBytes(const nlohmann::json& input);

// Preserves only documented FFI error codes at the public module boundary.
std::string stableFfiError(const std::string& error);

// Returns a validated lowercase 32-byte transaction hash, or empty on any
// malformed/failed wallet response.
std::string transactionId(const std::string& raw_response);

}  // namespace stablecoin_module::detail
