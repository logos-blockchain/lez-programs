#pragma once

#include <cstdint>
#include <string>
#include <vector>

#include <logos_json.h>
#include <logos_module_context.h>

// Universal Logos core module for the LEZ NFT program. Public methods form the
// generated API, so this header deliberately uses only standard C++ and Logos JSON
// types. Rust nft_ffi owns NFT codecs and message encoding; lez_core owns
// wallet/account I/O and transaction submission.
//
// An NFT is a definition (name, printable supply, metadata) plus one master holding
// with the print rights; the master prints copies into other holdings. Every credit
// (print, transfer) needs a holding of the same NFT that holds nothing.
//
// Every submitting method takes `fee_payer_id`: a funded wallet account that pays the
// fee, either a signer or another wallet account (it co-signs), never a non-signing
// participant. Every account id must be distinct (duplicate_account_id). Failures:
// invalid_fee_payer; transaction_refused (with `reason`, the wallet's error) when the
// wallet reports `success: false`; wallet_submission_failed on a transport failure or
// a reply that is not `{success: true, tx_hash}`. Success adds `transactionId`.
class NftModuleImpl : public LogosModuleContext {
public:
    NftModuleImpl() = default;
    ~NftModuleImpl() = default;

    /// Returns `{status,error,programId,programIdHex,networkFingerprint,imageIdHex}`.
    /// NFT_PROGRAM_ID names the deployed program (its header account) and is
    /// required. An optional NFT_PROGRAM_BIN must be the bytecode deployed there,
    /// behind an immutable header (a mutable one could be updated to other bytecode);
    /// its ImageID is reported as `imageIdHex` (empty without a binary) and is never
    /// used as an address.
    LogosMap programInfo();

    /// Reads and decodes an NFT definition, with its metadata. `definition_id`
    /// accepts 32-byte hex or base58. Success adds `definition`; failures use
    /// invalid_account_id, account_read_failed, nft_program_mismatch (no NFT state
    /// on the account), invalid_definition_data, invalid_account_data,
    /// config_missing, config_invalid, or backend_error.
    LogosMap inspectDefinition(const std::string& definition_id);

    /// Reads and decodes an NFT holding: a master (`printBalanceRaw`) or a copy
    /// (`owned`), both with `holdsNothing`. Success adds `holding`; failures follow
    /// the same read envelope, with invalid_holding_data.
    LogosMap inspectHolding(const std::string& holding_id);

    /// Discovers wallet-owned public NFT definitions, masters and copies from live
    /// reads. Skips accounts lez_core returns nothing for (unknown to the sequencer;
    /// lez_core reports a failed read the same way) and accounts without NFT state or
    /// whose NFT state doesn't decode. Fails with backend_error when the wallet can't
    /// list its accounts, a read fails in transport, or an account reply is malformed.
    /// Success adds `accounts`, sorted by lowercase accountIdHex.
    LogosMap walletNftAccounts();

    /// Creates an NFT: its definition and the master with the whole printable
    /// supply (N allows N - 1 prints). Both targets must be wallet accounts without
    /// NFT state (account_not_owned, account_not_empty) and sign. `name` is 1 to 64
    /// bytes (invalid_name); `printable_supply_raw` an exact u128 decimal above 0
    /// (bad_amount); `metadata_standard` Simple or Expanded
    /// (invalid_metadata_standard); `uri` and `creators` at most 256 bytes each
    /// (invalid_uri, invalid_creators).
    LogosMap createNft(const std::string& definition_target_id,
                       const std::string& master_target_id,
                       const std::string& name,
                       const nlohmann::json& printable_supply_raw,
                       const std::string& metadata_standard,
                       const std::string& uri,
                       const std::string& creators,
                       const std::string& fee_payer_id);

    /// Creates a holding of an NFT that holds nothing, ready to receive a copy or
    /// the master. The target must be a wallet account without NFT state, and signs.
    LogosMap initializeHolding(const std::string& definition_id,
                               const std::string& holding_target_id,
                               const std::string& fee_payer_id);

    /// Moves the sender's whole value: a copy, or a master with all its print
    /// rights. The sender signs and must hold something (nothing_to_transfer). The
    /// recipient must be a holding of the same NFT that holds nothing:
    /// recipient_not_initialized, recipient_definition_mismatch, recipient_not_empty.
    LogosMap transfer(const std::string& sender_holding_id,
                      const std::string& recipient_holding_id,
                      const std::string& fee_payer_id);

    /// Prints one copy from a master (not_a_master), which signs and must have a
    /// print balance above 1 (print_supply_exhausted). The recipient must be a
    /// holding of the same NFT that holds nothing, as for transfer.
    LogosMap printNft(const std::string& master_holding_id,
                      const std::string& recipient_holding_id,
                      const std::string& fee_payer_id);

    /// Burns `amount_raw` from a holding, which signs: up to a master's print
    /// balance, exactly 1 of an owned copy. The holding must be a master or copy
    /// (invalid_holding_data) of `definition_id` (holding_definition_mismatch) that
    /// holds something (nothing_to_burn).
    LogosMap burn(const std::string& definition_id,
                  const std::string& holding_id,
                  const nlohmann::json& amount_raw,
                  const std::string& fee_payer_id);

private:
    using NftOperation = char* (*)(const char*);

    std::vector<std::uint8_t> loadNftBinary() const;
    std::string loadNftProgramId() const;
    // The configured program, or {"error": config_missing | config_invalid | backend_error}.
    nlohmann::json nftProgramInfo();
    std::string normalizeAccountId(const std::string& id);
    nlohmann::json readPublicAccount(const std::string& account_id);
    nlohmann::json walletAccountIds();
    // nft_ffi's account status: empty, definition, master or copy.
    bool nftAccountStatus(const std::string& account_id,
                          nlohmann::json& status,
                          std::string& error);
    bool requireFreshOwnedAccount(const std::string& account_id, std::string& error);
    bool requireEmptyHoldingOf(const std::string& holding_id,
                               const std::string& definition_id,
                               std::string& error);
    LogosMap inspectAccount(const std::string& account_id,
                            NftOperation operation,
                            const char* payload_key);
    LogosMap planAndSubmit(NftOperation planner,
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
