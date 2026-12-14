#include "mock_nft_ffi.h"

#include <cstdlib>
#include <cstring>
#include <map>
#include <string>
#include <utility>
#include <vector>

extern "C" {
#include "nft_ffi.h"
}

namespace nft_test::ffi {
namespace {
using json = nlohmann::json;

std::map<std::string, std::string> defaults;
std::map<std::pair<std::string, std::string>, std::string> perAccount;
std::map<std::string, std::vector<json>> requests;

std::string ok(const json& value) { return json{{"ok", true}, {"value", value}}.dump(); }
std::string err(const std::string& error) { return json{{"ok", false}, {"error", error}}.dump(); }

// The id of the account read a request carries, "" if none.
std::string accountOf(const json& request) {
    for (const char* key : {"account", "definition", "holding"}) {
        const auto it = request.find(key);
        if (it != request.end() && it->is_object() && it->contains("id")
            && it->at("id").is_string()) {
            return it->at("id").get<std::string>();
        }
    }
    return {};
}

char* copy(const std::string& value) {
    auto* result = static_cast<char*>(std::malloc(value.size() + 1));
    if (result != nullptr) std::memcpy(result, value.c_str(), value.size() + 1);
    return result;
}
}  // namespace

void reset() {
    defaults.clear();
    perAccount.clear();
    requests.clear();
}
void success(const std::string& name, const json& value) { defaults[name] = ok(value); }
void failure(const std::string& name, const std::string& error) { defaults[name] = err(error); }
void successFor(const std::string& name, const std::string& account_id, const json& value) {
    perAccount[{name, account_id}] = ok(value);
}
void failureFor(const std::string& name, const std::string& account_id,
                const std::string& error) {
    perAccount[{name, account_id}] = err(error);
}
int calls(const std::string& name) { return static_cast<int>(requests[name].size()); }
json lastRequest(const std::string& name) {
    const auto it = requests.find(name);
    return it == requests.end() || it->second.empty() ? json() : it->second.back();
}

char* invoke(const char* name, const char* request_json) {
    const json request = json::parse(request_json);
    requests[name].push_back(request);
    const auto scripted = perAccount.find({name, accountOf(request)});
    if (scripted != perAccount.end()) return copy(scripted->second);
    const auto fallback = defaults.find(name);
    return fallback == defaults.end() ? nullptr : copy(fallback->second);
}
}  // namespace nft_test::ffi

#define NFT_MOCK(name) \
    extern "C" char* name(const char* request) { return nft_test::ffi::invoke(#name, request); }
NFT_MOCK(nft_program_id)
NFT_MOCK(nft_decode_definition)
NFT_MOCK(nft_decode_holding)
NFT_MOCK(nft_decode_account)
NFT_MOCK(nft_account_status)
NFT_MOCK(nft_create_plan)
NFT_MOCK(nft_initialize_holding_plan)
NFT_MOCK(nft_transfer_plan)
NFT_MOCK(nft_print_plan)
NFT_MOCK(nft_burn_plan)

extern "C" void nft_free(char* value) { std::free(value); }
