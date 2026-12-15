#pragma once

#include <string>

#include <nlohmann/json.hpp>

// Scripted nft_ffi replies. A reply registered for an account id answers requests about
// that account (the `account`, `definition` or `holding` read in the request); otherwise
// the function's default reply answers. An unscripted function returns null.
namespace nft_test::ffi {
void reset();
void success(const std::string& name, const nlohmann::json& value);
void failure(const std::string& name, const std::string& error);
void successFor(const std::string& name, const std::string& account_id,
                const nlohmann::json& value);
void failureFor(const std::string& name, const std::string& account_id,
                const std::string& error);
int calls(const std::string& name);
nlohmann::json lastRequest(const std::string& name);
}  // namespace nft_test::ffi
