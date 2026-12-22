#include "TokenUiBackend.h"

#include <QPointer>
#include <QVariant>
#include <QVariantList>
#include <QVariantMap>

#include "LogosWalletProvider.h"
#include "WalletDefinitions.h"
#include "WalletController.h"
#include "logos_sdk.h"

TokenUiBackend::TokenUiBackend(QObject* parent)
    : TokenUiBackendSimpleSource(parent)
{
}

void TokenUiBackend::onContextReady()
{
    m_logos = &modules();
    m_wallet = std::make_unique<LogosWalletProvider>(m_logos);
    m_walletController = std::make_unique<WalletController>(*m_wallet, QStringLiteral("TokenUI"));
    connect(m_walletController.get(), &WalletController::stateChanged,
            this, &TokenUiBackend::syncWalletState);
    syncWalletState();
    m_walletController->start();
}

TokenUiBackend::~TokenUiBackend() = default;

WalletAccountModel* TokenUiBackend::accountModel() const
{
    return m_walletController->accountModel();
}

QString TokenUiBackend::createAccountPublic()
{
    return m_walletController->createAccount(true);
}

QString TokenUiBackend::createAccountPrivate()
{
    return m_walletController->createAccount(false);
}

bool TokenUiBackend::setAccountAlias(QString accountId, QString alias)
{
    return m_walletController->setAccountAlias(accountId, alias);
}

bool TokenUiBackend::setPrimaryAccount(QString accountId)
{
    return m_walletController->setPrimaryAccount(accountId);
}

void TokenUiBackend::refreshAccounts()
{
    m_walletController->refresh();
}

void TokenUiBackend::refreshBalances()
{
    m_walletController->refresh();
}

QString TokenUiBackend::getBalance(QString accountIdHex, bool isPublic)
{
    return m_walletController->balance(accountIdHex, isPublic);
}

QString TokenUiBackend::createNewDefault(QString password)
{
    const QPointer<TokenUiBackend> guard(this);
    const QString mnemonic = m_walletController->createDefaultWallet(password);
    if (!guard)
        return {};
    syncWalletState();
    return mnemonic;
}

QString TokenUiBackend::createNew(QString configPath, QString storagePath, QString password)
{
    const QPointer<TokenUiBackend> guard(this);
    const QString mnemonic = m_walletController->createWallet(
        configPath, storagePath, password);
    if (!guard)
        return {};
    syncWalletState();
    return mnemonic;
}

bool TokenUiBackend::openExisting()
{
    const bool opened = m_walletController->open();
    syncWalletState();
    return opened;
}

bool TokenUiBackend::openExistingWithPassword(QString password)
{
    const bool opened = m_walletController->open(password, true);
    syncWalletState();
    return opened;
}

void TokenUiBackend::cancelSync()
{
    m_walletController->cancelSync();
    syncWalletState();
}

void TokenUiBackend::disconnectWallet()
{
    m_walletController->disconnect();
    syncWalletState();
}

void TokenUiBackend::syncWalletState()
{
    const WalletUiState& state = m_walletController->state();
    setIsWalletOpen(state.isWalletOpen);
    setWalletExists(state.walletExists);
    setConfigPath(state.configPath);
    setStoragePath(state.storagePath);
    setWalletHome(state.walletHome);
    setLastSyncedBlock(state.lastSyncedBlock);
    setCurrentBlockHeight(state.currentBlockHeight);
    setSequencerAddr(state.sequencerAddress);
    setSequencerReachable(state.sequencerReachable);
    setFeePayerId(state.feePayerId);
    setPrimaryAccountAddress(state.primaryAccountAddress);
    setPrimaryAccountName(state.primaryAccountName);
    setSyncError(state.syncError);
    setSyncStatus(state.syncStatus);
    setInitialSync(state.initialSync);
    setSyncProgressKnown(state.syncProgressKnown);
    setSyncCurrentBlock(state.syncCurrentBlock);
    setSyncTargetBlock(state.syncTargetBlock);
    setSyncRemainingBlocks(state.syncRemainingBlocks);
}

bool TokenUiBackend::setFeePayer(QString accountId)
{
    return m_walletController->setFeePayer(accountId);
}

QVariantMap TokenUiBackend::walletUnavailable() const
{
    return token_ui::errorResult(QStringLiteral("wallet_unavailable"));
}

// Every submit needs a synchronized wallet and a funded fee payer (LEZ charges public
// transactions, and fresh create targets cannot pay). Empty when clear to submit.
QVariantMap TokenUiBackend::submitBlocked() const
{
    if (!m_walletController->state().canSubmit())
        return walletUnavailable();
    if (m_walletController->state().feePayerId.isEmpty())
        return token_ui::errorResult(QStringLiteral("fee_payer_required"));
    return {};
}

QVariantMap TokenUiBackend::refreshAfterSubmit(QVariantMap result)
{
    if (token_ui::succeeded(result)
        && !result.value(QStringLiteral("transactionId")).toString().isEmpty()) {
        m_walletController->refresh();
    }
    return result;
}

QVariantMap TokenUiBackend::tokenProgramInfo()
{
    return m_logos->token_module.programInfo();
}

QVariantMap TokenUiBackend::inspectDefinition(QString definitionId)
{
    return m_logos->token_module.inspectDefinition(definitionId);
}

QVariantMap TokenUiBackend::inspectHolding(QString holdingId)
{
    return m_logos->token_module.inspectHolding(holdingId);
}

QVariantMap TokenUiBackend::walletTokenAccounts()
{
    if (!m_walletController->state().canSubmit())
        return walletUnavailable();
    return m_logos->token_module.walletTokenAccounts();
}

QVariantMap TokenUiBackend::nftProgramInfo()
{
    return m_logos->nft_module.programInfo();
}

QVariantMap TokenUiBackend::inspectNftDefinition(QString definitionId)
{
    return m_logos->nft_module.inspectDefinition(definitionId);
}

QVariantMap TokenUiBackend::inspectNftHolding(QString holdingId)
{
    return m_logos->nft_module.inspectHolding(holdingId);
}

QVariantMap TokenUiBackend::walletNftAccounts()
{
    if (!m_walletController->state().canSubmit())
        return walletUnavailable();
    return m_logos->nft_module.walletNftAccounts();
}

QVariantMap TokenUiBackend::walletDefinitions()
{
    if (!m_walletController->state().canSubmit())
        return token_ui::errorResult(QStringLiteral("wallet_not_ready"));
    return token_ui::walletDefinitions(
        { [this] { return m_logos->token_module.walletTokenAccounts(); },
          [this](const QString& id) { return m_logos->token_module.inspectDefinition(id); } },
        { [this] { return m_logos->nft_module.walletNftAccounts(); },
          [this](const QString& id) { return m_logos->nft_module.inspectDefinition(id); } });
}

QVariantMap TokenUiBackend::createFungible(QString definitionTargetId,
                                            QString holdingTargetId, QString name,
                                            QString totalSupplyRaw, QString mintAuthority)
{
    if (const QVariantMap blocked = submitBlocked(); !blocked.isEmpty())
        return blocked;
    return refreshAfterSubmit(m_logos->token_module.createFungible(
        definitionTargetId, holdingTargetId, name,
        QVariant::fromValue(totalSupplyRaw), mintAuthority,
        m_walletController->state().feePayerId));
}

QVariantMap TokenUiBackend::createNft(QString definitionTargetId, QString masterTargetId,
                                      QString name, QString printableSupplyRaw,
                                      QString metadataStandard, QString uri, QString creators)
{
    if (const QVariantMap blocked = submitBlocked(); !blocked.isEmpty())
        return blocked;
    return refreshAfterSubmit(m_logos->nft_module.createNft(
        definitionTargetId, masterTargetId, name, QVariant::fromValue(printableSupplyRaw),
        metadataStandard, uri, creators, m_walletController->state().feePayerId));
}

QVariantMap TokenUiBackend::initializeHolding(QString definitionId, QString holdingTargetId)
{
    if (const QVariantMap blocked = submitBlocked(); !blocked.isEmpty())
        return blocked;
    return refreshAfterSubmit(
        m_logos->token_module.initializeHolding(definitionId, holdingTargetId,
        m_walletController->state().feePayerId));
}

QVariantMap TokenUiBackend::transfer(QString senderHoldingId, QString recipientHoldingId,
                                     QString amountRaw)
{
    if (const QVariantMap blocked = submitBlocked(); !blocked.isEmpty())
        return blocked;
    return refreshAfterSubmit(m_logos->token_module.transfer(
        senderHoldingId, recipientHoldingId, QVariant::fromValue(amountRaw),
        m_walletController->state().feePayerId));
}

QVariantMap TokenUiBackend::burn(QString definitionId, QString holdingId, QString amountRaw)
{
    if (const QVariantMap blocked = submitBlocked(); !blocked.isEmpty())
        return blocked;
    return refreshAfterSubmit(m_logos->token_module.burn(
        definitionId, holdingId, QVariant::fromValue(amountRaw),
        m_walletController->state().feePayerId));
}

QVariantMap TokenUiBackend::mint(QString definitionId, QString holdingId, QString amountRaw)
{
    if (const QVariantMap blocked = submitBlocked(); !blocked.isEmpty())
        return blocked;
    return refreshAfterSubmit(m_logos->token_module.mint(
        definitionId, holdingId, QVariant::fromValue(amountRaw),
        m_walletController->state().feePayerId));
}

QVariantMap TokenUiBackend::mintWithAuthority(QString definitionId, QString holdingId,
                                               QString authorityId, QString amountRaw)
{
    if (const QVariantMap blocked = submitBlocked(); !blocked.isEmpty())
        return blocked;
    return refreshAfterSubmit(m_logos->token_module.mintWithAuthority(
        definitionId, holdingId, authorityId, QVariant::fromValue(amountRaw),
        m_walletController->state().feePayerId));
}

QVariantMap TokenUiBackend::setAuthority(QString definitionId, QString newAuthority)
{
    if (const QVariantMap blocked = submitBlocked(); !blocked.isEmpty())
        return blocked;
    return refreshAfterSubmit(
        m_logos->token_module.setAuthority(definitionId, newAuthority,
        m_walletController->state().feePayerId));
}

QVariantMap TokenUiBackend::setAuthorityWithAuthority(QString definitionId,
                                                       QString authorityId,
                                                       QString newAuthority)
{
    if (const QVariantMap blocked = submitBlocked(); !blocked.isEmpty())
        return blocked;
    return refreshAfterSubmit(m_logos->token_module.setAuthorityWithAuthority(
        definitionId, authorityId, newAuthority,
        m_walletController->state().feePayerId));
}

QVariantMap TokenUiBackend::initializeNftHolding(QString definitionId,
                                                 QString holdingTargetId)
{
    if (const QVariantMap blocked = submitBlocked(); !blocked.isEmpty())
        return blocked;
    return refreshAfterSubmit(m_logos->nft_module.initializeHolding(
        definitionId, holdingTargetId, m_walletController->state().feePayerId));
}

QVariantMap TokenUiBackend::transferNft(QString senderHoldingId, QString recipientHoldingId)
{
    if (const QVariantMap blocked = submitBlocked(); !blocked.isEmpty())
        return blocked;
    return refreshAfterSubmit(m_logos->nft_module.transfer(
        senderHoldingId, recipientHoldingId, m_walletController->state().feePayerId));
}

QVariantMap TokenUiBackend::printNft(QString masterHoldingId, QString recipientHoldingId)
{
    if (const QVariantMap blocked = submitBlocked(); !blocked.isEmpty())
        return blocked;
    return refreshAfterSubmit(m_logos->nft_module.printNft(
        masterHoldingId, recipientHoldingId, m_walletController->state().feePayerId));
}

QVariantMap TokenUiBackend::burnNft(QString definitionId, QString holdingId, QString amountRaw)
{
    if (const QVariantMap blocked = submitBlocked(); !blocked.isEmpty())
        return blocked;
    return refreshAfterSubmit(m_logos->nft_module.burn(
        definitionId, holdingId, QVariant::fromValue(amountRaw),
        m_walletController->state().feePayerId));
}
