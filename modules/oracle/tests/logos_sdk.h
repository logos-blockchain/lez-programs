#pragma once

#include <cstdint>
#include <set>
#include <string>
#include <unordered_map>
#include <vector>

#include <logos_json.h>
#include <nlohmann/json.hpp>

#if __has_include(<logos_call_error.h>)
#include <logos_call_error.h>
#else
namespace logos {
struct CallError {
    std::string code;
    std::string message;
    std::string origin;
    bool ok() const { return code.empty(); }
};
}  // namespace logos
#endif

// Test-only replacement for the generated lez_core client: the same signatures as the
// module-lib API (std types, `logos::CallError*`, `int timeout_ms`), so a call the real
// client would reject fails to compile here too. No wallet or sequencer is contacted.
struct TestLezCore {
    struct Submission {
        std::vector<std::string> accounts;
        std::uint64_t root;
        std::vector<bool> signers;
        std::vector<std::uint8_t> message;
        std::string payer;
        std::vector<std::string> programs;
    };

    // Account id (hex) -> get_account_public's reply. Unknown ids reply "", as lez_core
    // does for an account the sequencer doesn't know, and get_balance "0".
    std::unordered_map<std::string, std::string> accounts;
    // Reads that fail in transport.
    std::set<std::string> failing_reads;
    // Reads the wallet fails: get_account_public and get_balance both reply "".
    std::set<std::string> unreadable;
    std::vector<std::string> reads;

    LogosList inventory = LogosList::array();
    bool inventory_fails = false;

    // base58 -> hex; account_id_to_base58 answers "b58:<hex>".
    std::unordered_map<std::string, std::string> base58;

    std::string submission_reply = R"({"success":true,"tx_hash":"test-transaction"})";
    bool submission_fails = false;
    std::vector<Submission> submissions;

    LogosList list_accounts(logos::CallError* err = nullptr, int /*timeout_ms*/ = 0) {
        if (inventory_fails) return fail(err), LogosList();
        return inventory;
    }

    std::string get_account_public(const std::string& account_id_hex,
                                   logos::CallError* err = nullptr,
                                   int /*timeout_ms*/ = 0) {
        reads.push_back(account_id_hex);
        if (failing_reads.count(account_id_hex) != 0) return fail(err), std::string();
        const auto it = accounts.find(account_id_hex);
        return it == accounts.end() || unreadable.count(account_id_hex) != 0 ? std::string()
                                                                             : it->second;
    }

    std::string get_balance(const std::string& account_id_hex,
                            bool /*is_public*/,
                            logos::CallError* err = nullptr,
                            int /*timeout_ms*/ = 0) {
        balance_reads.push_back(account_id_hex);
        if (failing_reads.count(account_id_hex) != 0) return fail(err), std::string();
        return unreadable.count(account_id_hex) != 0 ? std::string() : std::string("0");
    }
    std::vector<std::string> balance_reads;

    std::string account_id_to_base58(const std::string& account_id_hex,
                                     logos::CallError* /*err*/ = nullptr,
                                     int /*timeout_ms*/ = 0) {
        return "b58:" + account_id_hex;
    }

    std::string account_id_from_base58(const std::string& base58_str,
                                       logos::CallError* /*err*/ = nullptr,
                                       int /*timeout_ms*/ = 0) {
        const auto it = base58.find(base58_str);
        return it == base58.end() ? std::string() : it->second;
    }

    std::string send_generic_public_transaction(
        const std::vector<std::string>& account_ids,
        uint64_t root_mention,
        const LogosList& signing_requirements,
        const std::vector<uint8_t>& message,
        const std::string& payer_account_id_hex,
        const std::vector<std::string>& actor_state_program_account_ids_hex,
        const std::string& /*fee_params_json*/,
        bool /*dry_run*/,
        logos::CallError* err = nullptr,
        int /*timeout_ms*/ = 0) {
        if (submission_fails) return fail(err), std::string();
        submissions.push_back({account_ids, root_mention,
                               signing_requirements.get<std::vector<bool>>(), message,
                               payer_account_id_hex, actor_state_program_account_ids_hex});
        return submission_reply;
    }

private:
    static void fail(logos::CallError* err) {
        if (err != nullptr) err->code = "object_unavailable";
    }
};

struct LogosModules {
    TestLezCore lez_core;
};
