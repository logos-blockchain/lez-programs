#ifndef TOKEN_UI_BACKEND_H
#define TOKEN_UI_BACKEND_H

#include <memory>

#include <QObject>
#include <QString>
#include <QVariantMap>
#include <QVariantList>

#include "rep_TokenUiBackend_source.h"

#include "WalletAccountModel.h"
#include "logos_module_context.h"

class LogosAPI;
struct LogosModules;
class LogosWalletProvider;
class WalletController;

// Source-side implementation of the Token UI view contract. Wallet lifecycle
// stays in the reusable shared wallet classes; fungible token reads and
// submissions go to the token_module core module, NFT ones to nft_module.
// Runs as the core module token_ui_backend ("backend": "module").
class TokenUiBackend : public TokenUiBackendSimpleSource,
                       public LogosModuleContext {
    Q_OBJECT
    Q_PROPERTY(WalletAccountModel* accountModel READ accountModel CONSTANT)

public:
    explicit TokenUiBackend(QObject* parent = nullptr);
    ~TokenUiBackend() override;

    // modules() is live from here: builds the wallet.
    void onContextReady() override;

    WalletAccountModel* accountModel() const;

public slots:
    QString createAccountPublic() override;
    QString createAccountPrivate() override;
    bool setAccountAlias(QString accountId, QString alias) override;
    bool setPrimaryAccount(QString accountId) override;
    void refreshAccounts() override;
    void refreshBalances() override;
    QString getBalance(QString accountIdHex, bool isPublic) override;
    QString createNewDefault(QString password) override;
    QString createNew(QString configPath, QString storagePath, QString password) override;
    bool openExisting() override;
    bool openExistingWithPassword(QString password) override;
    void cancelSync() override;
    void disconnectWallet() override;
    bool setFeePayer(QString accountId) override;

    QVariantMap tokenProgramInfo() override;
    QVariantMap inspectDefinition(QString definitionId) override;
    QVariantMap inspectHolding(QString holdingId) override;
    QVariantMap walletTokenAccounts() override;
    QVariantMap nftProgramInfo() override;
    QVariantMap inspectNftDefinition(QString definitionId) override;
    QVariantMap inspectNftHolding(QString holdingId) override;
    QVariantMap walletNftAccounts() override;
    QVariantMap walletDefinitions() override;

    QVariantMap createFungible(QString definitionTargetId, QString holdingTargetId,
                               QString name, QString totalSupplyRaw,
                               QString mintAuthority) override;
    QVariantMap createNft(QString definitionTargetId, QString masterTargetId,
                          QString name, QString printableSupplyRaw,
                          QString metadataStandard, QString uri,
                          QString creators) override;

    QVariantMap initializeHolding(QString definitionId, QString holdingTargetId) override;
    QVariantMap transfer(QString senderHoldingId, QString recipientHoldingId,
                          QString amountRaw) override;
    QVariantMap burn(QString definitionId, QString holdingId, QString amountRaw) override;
    QVariantMap mint(QString definitionId, QString holdingId, QString amountRaw) override;
    QVariantMap mintWithAuthority(QString definitionId, QString holdingId,
                                  QString authorityId, QString amountRaw) override;
    QVariantMap setAuthority(QString definitionId, QString newAuthority) override;
    QVariantMap setAuthorityWithAuthority(QString definitionId, QString authorityId,
                                          QString newAuthority) override;

    QVariantMap initializeNftHolding(QString definitionId,
                                     QString holdingTargetId) override;
    QVariantMap transferNft(QString senderHoldingId, QString recipientHoldingId) override;
    QVariantMap printNft(QString masterHoldingId, QString recipientHoldingId) override;
    QVariantMap burnNft(QString definitionId, QString holdingId, QString amountRaw) override;

private:
    void syncWalletState();
    QVariantMap walletUnavailable() const;
    QVariantMap submitBlocked() const;
    QVariantMap refreshAfterSubmit(QVariantMap result);

    // modules(), shared with the wallet provider. Set in onContextReady().
    LogosModules* m_logos = nullptr;
    std::unique_ptr<LogosWalletProvider> m_wallet;
    std::unique_ptr<WalletController> m_walletController;
};

#endif // TOKEN_UI_BACKEND_H
