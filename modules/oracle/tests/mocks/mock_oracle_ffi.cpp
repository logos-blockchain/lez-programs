#include "mock_oracle_ffi.h"

#include <cstdlib>
#include <cstring>
#include <map>
#include <string>
#include <vector>

extern "C" {
#include "oracle_ffi.h"
}

namespace oracle_test::ffi {
namespace {
using json = nlohmann::json;

std::map<std::string, std::string> replies;
std::map<std::string, std::vector<json>> requests;

char* copy(const std::string& value) {
    auto* result = static_cast<char*>(std::malloc(value.size() + 1));
    if (result != nullptr) std::memcpy(result, value.c_str(), value.size() + 1);
    return result;
}
}  // namespace

void reset() {
    replies.clear();
    requests.clear();
}
void success(const std::string& name, const json& value) {
    replies[name] = json{{"ok", true}, {"value", value}}.dump();
}
void failure(const std::string& name, const std::string& error) {
    replies[name] = json{{"ok", false}, {"error", error}}.dump();
}
int calls(const std::string& name) { return static_cast<int>(requests[name].size()); }
json lastRequest(const std::string& name) {
    const auto it = requests.find(name);
    return it == requests.end() || it->second.empty() ? json() : it->second.back();
}

char* invoke(const char* name, const char* request_json) {
    requests[name].push_back(json::parse(request_json));
    const auto reply = replies.find(name);
    return reply == replies.end() ? nullptr : copy(reply->second);
}
}  // namespace oracle_test::ffi

#define ORACLE_MOCK(name) \
    extern "C" char* name(const char* request) { return oracle_test::ffi::invoke(#name, request); }
ORACLE_MOCK(oracle_program_id)
ORACLE_MOCK(oracle_feed_addresses)
ORACLE_MOCK(oracle_feed_state)
ORACLE_MOCK(oracle_create_current_tick_account_plan)
ORACLE_MOCK(oracle_create_price_accounts_plan)
ORACLE_MOCK(oracle_update_current_tick_plan)
ORACLE_MOCK(oracle_record_tick_plan)
ORACLE_MOCK(oracle_publish_price_plan)

extern "C" void oracle_free(char* value) { std::free(value); }
