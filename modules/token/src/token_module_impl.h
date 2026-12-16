#pragma once

#include <cstdint>
#include <string>
#include <vector>

#include <logos_json.h>
#include <logos_module_context.h>

// Universal Logos core module for the LEZ Token program (fungible tokens). Public
// methods form the generated API, so this header deliberately uses only standard C++
// and Logos JSON types. Rust token_ffi owns token codecs and message encoding;
// lez_core owns wallet/account I/O and transaction submission.
//
// Every submitting method takes `fee_payer_id`: a funded wallet account that pays the
// fee, either a signer or another wallet account (it co-signs), never a non-signing
// participant. Failures: invalid_fee_payer; transaction_refused (with `reason`, the
// wallet's error) when the wallet refuses or fails to send; wallet_submission_failed
// on a transport failure. Success adds `transactionId`.
class TokenModuleImpl : public LogosModuleContext {
public:
    TokenModuleImpl() = default;
    ~TokenModuleImpl() = default;

    /// Returns `{status,error,programId,programIdHex,networkFingerprint,imageIdHex}`.
    /// TOKEN_PROGRAM_ID names the deployed program (its header account) and is
    /// required. An optional TOKEN_PROGRAM_BIN must be the bytecode deployed
    /// there, behind an immutable header; its ImageID is reported as `imageIdHex`
    /// (empty without a binary) and is never used as an address.
    LogosMap programInfo();

    /// Reads and decodes any public token definition. `definition_id` accepts
    /// 32-byte hex or base58. Success adds `definition`; failures use
    /// invalid_account_id, account_read_failed, token_program_mismatch (no token
    /// state on the account), invalid_definition_data, invalid_account_data,
    /// config_missing, config_invalid, or backend_error.
    LogosMap inspectDefinition(const std::string& definition_id);

    /// Reads and decodes any public token holding. Success adds `holding`;
    /// failures follow the same read envelope, with invalid_holding_data.
    LogosMap inspectHolding(const std::string& holding_id);

    /// Discovers wallet-owned public token definitions and holdings from live
    /// reads. Accounts without token state, unreadable or undecodable ones are
    /// skipped. Success adds `accounts`, sorted by lowercase accountIdHex.
    LogosMap walletTokenAccounts();

    /// Creates a fungible definition and its initial holding. Both targets must be
    /// wallet accounts without token state (account_not_owned, account_not_empty)
    /// and sign. `name` is 1 to 64 bytes (invalid_name). `total_supply_raw` is an
    /// exact non-negative u128 decimal. `mint_authority`: none, self, or account ID.
    LogosMap createFungible(const std::string& definition_target_id,
                            const std::string& holding_target_id,
                            const std::string& name,
                            const nlohmann::json& total_supply_raw,
                            const std::string& mint_authority,
                            const std::string& fee_payer_id);

    /// Creates a zero holding of a definition. The target must be a wallet account
    /// without token state, and signs.
    LogosMap initializeHolding(const std::string& definition_id,
                               const std::string& holding_target_id,
                               const std::string& fee_payer_id);

    /// Transfers an exact raw amount. The sender signs. The recipient must already
    /// be a holding of the same token: recipient_not_initialized,
    /// recipient_definition_mismatch.
    LogosMap transfer(const std::string& sender_holding_id,
                      const std::string& recipient_holding_id,
                      const nlohmann::json& amount_raw,
                      const std::string& fee_payer_id);

    /// Burns an exact raw amount. The holding signs.
    LogosMap burn(const std::string& definition_id,
                  const std::string& holding_id,
                  const nlohmann::json& amount_raw,
                  const std::string& fee_payer_id);

    /// Mints through self authority: the definition signs. The recipient must be a
    /// holding of this definition, as for transfer.
    LogosMap mint(const std::string& definition_id,
                  const std::string& holding_id,
                  const nlohmann::json& amount_raw,
                  const std::string& fee_payer_id);

    /// Mints through an external authority: the authority signs. The recipient
    /// must be a holding of this definition, as for transfer.
    LogosMap mintWithAuthority(const std::string& definition_id,
                               const std::string& holding_id,
                               const std::string& authority_id,
                               const nlohmann::json& amount_raw,
                               const std::string& fee_payer_id);

    /// Rotates or renounces self authority. `new_authority`: none, self, or
    /// account ID. The definition signs.
    LogosMap setAuthority(const std::string& definition_id,
                          const std::string& new_authority,
                          const std::string& fee_payer_id);

    /// Rotates or renounces an external authority. The current authority signs.
    LogosMap setAuthorityWithAuthority(const std::string& definition_id,
                                       const std::string& authority_id,
                                       const std::string& new_authority,
                                       const std::string& fee_payer_id);

private:
    using TokenOperation = char* (*)(const char*);

    std::vector<std::uint8_t> loadTokenBinary() const;
    std::string loadTokenProgramId() const;
    // The configured program, or {"error": config_missing | config_invalid | backend_error}.
    nlohmann::json tokenProgramInfo();
    std::string normalizeAccountId(const std::string& id);
    nlohmann::json readPublicAccount(const std::string& account_id);
    nlohmann::json walletAccountIds();
    // token_ffi's account status: empty, definition, or holding (with its definition).
    bool tokenAccountStatus(const std::string& account_id,
                            nlohmann::json& status,
                            std::string& error);
    bool requireFreshOwnedAccount(const std::string& account_id, std::string& error);
    bool requireHoldingOf(const std::string& holding_id,
                          const std::string& definition_id,
                          std::string& error);
    LogosMap inspectAccount(const std::string& account_id,
                            TokenOperation operation,
                            const char* payload_key);
    bool normalizeAuthority(const std::string& authority,
                            std::string& normalized);
    LogosMap planAndSubmit(TokenOperation planner,
                           nlohmann::json request,
                           const std::string& fee_payer_id);
    LogosMap submitPlan(const nlohmann::json& plan,
                        const std::string& program_id_hex,
                        const std::string& fee_payer_id);

    bool programInfoResolved_ = false;
    std::string programId_;
    std::string programIdHex_;
    std::string imageIdHex_;
};
