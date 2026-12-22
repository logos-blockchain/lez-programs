#ifndef AMM_UI_BACKEND_H
#define AMM_UI_BACKEND_H

#include <memory>

#include <QByteArray>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QVariant>
#include <QVariantList>
#include <QVariantMap>

#include "rep_AmmUiBackend_source.h"

#include "WalletAccountModel.h"
#include "WalletController.h"
#include "logos_module_context.h"

struct LogosModules;
class LogosWalletProvider;
class RegistryLoader;
class SequencerIdentityProbe;
class WalletPortfolioService;
struct WalletPortfolioResult;

// Source-side implementation of the AmmUiBackend .rep interface.
// Inheriting from AmmUiBackendSimpleSource gives us the generated PROPs and
// SLOTs from AmmUiBackend.rep — all the simple ones flow over QtRO.
//
// The AMM business logic (pool resolution, swaps, add-liquidity) lives in the
// amm_module core Logos module; this backend owns only wallet-session lifecycle
// and forwards every AMM slot to modules().amm_module. A new LP holding comes from
// the generic createAccountPublic() slot; the QML flow puts its id in the
// createPool / addLiquidity request.
// Runs as the core module amm_ui_backend ("backend": "module").
class AmmUiBackend : public AmmUiBackendSimpleSource,
                     public LogosModuleContext {
    Q_OBJECT
    Q_PROPERTY(WalletAccountModel* accountModel READ accountModel CONSTANT)

public:
    explicit AmmUiBackend(QObject* parent = nullptr);
    ~AmmUiBackend() override;

    // modules() is live from here: builds the wallet and loads the registry.
    void onContextReady() override;

    WalletAccountModel* accountModel() const;

public slots:
    // Overrides of the pure-virtual slots generated from the .rep.
    QString createAccountPublic() override;
    QString createAccountPrivate() override;
    void refreshAccounts() override;
    void refreshBalances() override;
    QString getBalance(QString accountIdHex, bool isPublic) override;
    // Return the new wallet's BIP39 mnemonic (empty string on failure) so the
    // UI can force a one-time seed-phrase backup step.
    QString createNewDefault(QString password) override;
    QString createNew(QString configPath, QString storagePath, QString password) override;
    bool openExisting() override;
    bool openExistingWithPassword(QString password) override;
    void cancelSync() override;
    void disconnectWallet() override;
    bool setFeePayer(QString accountId) override;
    bool setAccountAlias(QString accountId, QString alias) override;
    bool setPrimaryAccount(QString accountId) override;

    // AMM — all forwarded to the amm_module core module.
    QVariantMap resolvePoolAccount(QString defAHex, QString defBHex) override;
    QVariantMap configAccount() override;
    QVariantMap transferOwnership(QVariantMap request) override;
    QVariantMap createPriceObservations(QVariantMap request) override;
    QVariantMap createOraclePriceAccount(QVariantMap request) override;
    QString swapExactInput(QString defAHex, QString defBHex, QString userInputHoldingHex,
                            QString userOutputHoldingHex, QString amountInDecimal,
                            QString minOutDecimal, QString deadlineDecimal) override;
    QVariantMap swapExactInQuote(QString tokenInHex, QString tokenOutHex,
                                  QString amountInDecimal, int slippageBps) override;
    QVariantMap swapExactOutQuote(QString tokenInHex, QString tokenOutHex,
                                   QString amountOutDecimal, int slippageBps) override;
    QString swapExactOutput(QString defAHex, QString defBHex, QString userInputHoldingHex,
                             QString userOutputHoldingHex, QString amountOutDecimal,
                             QString maxInDecimal, QString deadlineDecimal) override;
    QVariantMap confirmedSwap(QVariantMap request) override;
    // Current RegistryLoader token snapshot: local files, fetched registry, disk
    // cache, or no source. See .rep tokenList() for precedence and trust limits;
    // source-provided labels and ids are not checked against chain state here.
    QVariantList tokenList() override;
    // Create-pool preview (createPoolQuote, read-only) and submit (createPool). The caller
    // supplies lpHoldingId in the request, so createPool forwards to the module and
    // creates no wallet accounts here.
    QVariantMap createPoolQuote(QVariantMap request) override;
    // Read-only add-liquidity preview (forwards to the module).
    QVariantMap addLiquidityQuote(QVariantMap request) override;
    QVariantMap createPool(QVariantMap request) override;
    // Add-liquidity submit. Forwards to the module; the flow supplies the LP holding in
    // the request (an existing one, or a new account with initializeLpHolding set) and
    // the backend creates no wallet accounts here.
    QVariantMap addLiquidity(QVariantMap request) override;
    // Read-only remove-liquidity preview (forwards to the module).
    QVariantMap removeLiquidityQuote(QVariantMap request) override;
    // Remove-liquidity submit. Forwards to the module; unlike create/add nothing fresh
    // is created — the request names the existing LP holding to burn from and the two
    // token holdings that receive the withdrawal.
    QVariantMap removeLiquidity(QVariantMap request) override;
    // Lists the wallet's fungible token holdings for the account selector.
    QVariantList tokenHoldings() override;
    // Current RegistryLoader pool snapshot; same sources and trust limits as
    // tokenList(). This slot performs no file/network/chain read.
    QVariantList poolList() override;
    // The AMM's supported fee tiers (raw bps) for the fee selector.
    QVariantList feeTiers() override;
    // Resolves the liquidity token selector rows for the app-owned id set
    // (configured ∪ persisted custom; held-but-unlisted tokens are added by id).
    QVariantList resolveTokens() override;
    // Validates + persists a user-pasted custom token id (see the .rep).
    QVariantMap addCustomToken(QString tokenId) override;
    // Re-loads the known-tokens / known-pools registry (bumps registryRevision).
    void refreshRegistry() override;
    // Persists the registry URL (global setting) and reloads the registry from it.
    void saveRegistryUrl(QString url) override;
    // Switches the active network (re-filters the loaded registry, no re-fetch).
    void selectNetwork(QString id) override;

private:
    void syncWalletState();
    QVariantMap submitBlocked() const;
    QVariantMap withFeePayer(QVariantMap request) const;
    // The registry URL persisted as a global (per-user) QSettings value — the
    // source RegistryLoader falls back to when AMM_REGISTRY_URL is unset. The
    // getter returns "" when none is set.
    QString loadRegistryUrlSetting() const;
    void storeRegistryUrlSetting(const QString& url) const;
    // Persisted custom (user-pasted) token ids. Stored as a JSON array of id
    // strings at customTokenStorePath(); missing/unreadable ⇒ empty. The path is
    // CUSTOM_TOKEN_CONFIG if set, else a per-user app-data fallback.
    QStringList loadCustomTokenIds() const;
    bool saveCustomTokenIds(const QStringList& ids) const;
    QString customTokenStorePath() const;
    // Copies the custom tokens and the registry cache the ui-host backend kept,
    // once each, where there are none here yet.
    void migrateLegacyData();
    QStringList knownTokenIds() const;
    void resetPortfolioPrograms();
    void syncPortfolioNetwork(const WalletUiState& previous, const WalletUiState& state);
    bool resolveProgramIds();
    QVariantList portfolioDefinitions(const QStringList& tokenIds);
    void configureNetworkIdentity();
    void publishNetworkState();
    void refreshPortfolio();
    void applyPortfolio(WalletPortfolioResult result);

    // Handle for the amm_module core module (resolvePool / swapExactInput /
    // resolveTokens). The module wraps the amm_ffi brain and
    // reaches the shared wallet through its own lez_core dependency;
    // the wallet provider uses this same modules() so both resolve that one
    // shared wallet instance. Set in onContextReady().
    LogosModules* m_logos = nullptr;
    std::unique_ptr<LogosWalletProvider> m_wallet;
    std::unique_ptr<WalletController> m_walletController;
    WalletUiState m_lastWalletState;
    // Known-tokens / known-pools snapshot source (local files, fetched registry, or
    // disk cache).
    std::unique_ptr<RegistryLoader> m_registry;
    std::unique_ptr<WalletPortfolioService> m_portfolio;
    std::unique_ptr<SequencerIdentityProbe> m_networkProbe;

    QString m_tokenProgramIdCache;
    QByteArray m_tokenIdl;
    QByteArray m_ammIdl;
};

#endif // AMM_UI_BACKEND_H
