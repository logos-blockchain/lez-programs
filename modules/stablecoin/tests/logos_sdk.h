#pragma once

#include <logos_call_error.h>
#include <nlohmann/json.hpp>
#include <cstdint>
#include <map>
#include <string>
#include <vector>

// Wallet test double for the generated universal dependency client.
struct TestLezCore {
    struct Submission {
        std::vector<std::string> accounts;
        std::uint64_t root;
        std::vector<bool> grants;
        std::vector<std::uint8_t> message;
        std::string payer;
        std::vector<std::string> programs;
    };
    std::map<std::string, std::string> accounts;
    std::map<std::string, std::string> base58_ids;
    nlohmann::json inventory = nlohmann::json::array();
    std::vector<Submission> submissions;
    std::vector<std::string> reads;
    std::string reply;
    std::string balance = "0";
    bool local_sequencer = false;
    int local_handle_checks = 0;
    int sequencer_address_reads = 0;

    std::string account_id_from_base58(const std::string& id) {
        const auto entry = base58_ids.find(id);
        return entry == base58_ids.end() ? std::string() : entry->second;
    }
    std::string get_balance(const std::string&, bool is_public, logos::CallError*) {
        return is_public ? balance : "";
    }
    std::string getBlocks(const std::string& before, const std::string& limit, logos::CallError*) {
        if (before.empty() && limit == "0") ++local_handle_checks;
        return local_sequencer ? "[]" : "";
    }
    std::string get_sequencer_addr(logos::CallError*) {
        ++sequencer_address_reads;
        return {};
    }
    nlohmann::json list_accounts(logos::CallError*) { return inventory; }
    std::string get_account_public(const std::string& id, logos::CallError*) {
        reads.push_back(id);
        auto entry = accounts.find(id);
        return entry == accounts.end() ? R"({"exists":false,"nonce":"0","actor_states":[]})" : entry->second;
    }
    std::string send_generic_public_transaction(const std::vector<std::string>& ids, std::uint64_t root,
                                                const std::vector<bool>& grants,
                                                const std::vector<std::uint8_t>& message,
                                                const std::string& payer,
                                                const std::vector<std::string>& programs,
                                                const std::string&, bool, logos::CallError*) {
        submissions.push_back({ids, root, grants, message, payer, programs});
        return reply;
    }
};
struct LogosModules {
    TestLezCore lez_core;
};
