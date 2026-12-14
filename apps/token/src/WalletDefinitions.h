#ifndef TOKEN_UI_WALLET_DEFINITIONS_H
#define TOKEN_UI_WALLET_DEFINITIONS_H

#include <functional>

#include <QString>
#include <QVariantMap>

// The Inspect view's records, built from token_module's and nft_module's results. Kept
// apart from TokenUiBackend so it can be tested without the generated Logos SDK.
namespace token_ui {

QVariantMap errorResult(const QString& error);
bool succeeded(const QVariantMap& result);

// One module's reads: its wallet accounts (walletTokenAccounts / walletNftAccounts) and
// its inspectDefinition.
struct ModuleReads {
    std::function<QVariantMap()> walletAccounts;
    std::function<QVariantMap(const QString&)> inspectDefinition;
};

// { status: "ok", definitions, unavailable } or { status: "error", error }. Token records
// have type "fungible", NFT records "nonFungible". A failed read is an error rather than an
// empty list, so it can't pass for a wallet that holds no definitions. A module without a
// configured program (config_missing) contributes nothing; one configured wrongly
// (config_invalid) contributes nothing either but is listed in `unavailable` as
// { program, error }. Neither readable is an error.
QVariantMap walletDefinitions(const ModuleReads& tokens, const ModuleReads& nfts);

}  // namespace token_ui

#endif
