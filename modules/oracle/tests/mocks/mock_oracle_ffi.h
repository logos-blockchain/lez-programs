#pragma once

#include <string>

#include <nlohmann/json.hpp>

// Scripted oracle_ffi replies, one per function. An unscripted function returns null.
namespace oracle_test::ffi {
void reset();
void success(const std::string& name, const nlohmann::json& value);
void failure(const std::string& name, const std::string& error);
int calls(const std::string& name);
nlohmann::json lastRequest(const std::string& name);
}  // namespace oracle_test::ffi
