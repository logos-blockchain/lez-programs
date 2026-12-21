#pragma once

#include <string>

#include <nlohmann/json_fwd.hpp>

namespace oracle_module::detail {

// The program loader's account id (LEZ `PROGRAM_LOADER_ACCOUNT_ID`): a program's
// header is the loader's actor state on the header account.
inline constexpr char PROGRAM_LOADER_ID_HEX[] =
    "fefefefefefefefefefefefefefefefefefefefefefefefefefefefefefefefe";

// Parses lez_core's get_account_public result, `{ nonce, actor_states: [{ program,
// data }] }`, into `account` with the same keys, hex lowercased. False if it is not
// that shape: a decimal nonce, 32-byte program ids, even-length hex data.
bool parseLezAccount(const std::string& raw, nlohmann::json& account);

// The data hex of `program_hex`'s actor state in a parsed account, "" if it has none.
std::string actorStateHex(const nlohmann::json& account, const std::string& program_hex);

}  // namespace oracle_module::detail
