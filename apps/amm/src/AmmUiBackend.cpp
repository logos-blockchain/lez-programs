#include "AmmUiBackend.h"

#include <utility>

#include <QByteArray>
#include <QDebug>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonParseError>
#include <QJsonValue>
#include <QPointer>
#include <QSettings>
#include <QTimer>
#include <QUrl>

#include "LogosWalletProvider.h"
#include "LegacyData.h"
#include "RegistryLoader.h"
#include "SwapConfirmation.h"
#include "SequencerIdentityProbe.h"
#include "SequencerNetworkSettings.h"
#include "WalletController.h"
#include "WalletPortfolioService.h"
#include "logos_sdk.h"

namespace {
// Global (per-user) settings store, shared with WalletController's scope
// (QSettings("Logos", "AmmUI")). The registry URL is a per-user setting, not
// per-wallet, so it lives here rather than in the wallet home.
const char SETTINGS_ORG[] = "Logos";
const char SETTINGS_APP[] = "AmmUI";
const char REGISTRY_URL_KEY[] = "registryUrl";

constexpr char WALLET_NETWORK_ENV[] = "LOGOS_WALLET_NETWORK";
constexpr char LEGACY_NETWORK_ENV[] = "AMM_UI_NETWORK";
constexpr char WALLET_DEVNET_FILE_ENV[] = "LOGOS_WALLET_DEVNET_FILE";
constexpr char LEGACY_DEVNET_FILE_ENV[] = "AMM_UI_DEVNET_FILE";

QByteArray resource(const QString& path)
{
    QFile file(path);
    return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

QString environmentValue(const char* primary, const char* fallback)
{
    const QByteArray value = qgetenv(primary);
    return QString::fromLocal8Bit(value.isEmpty() ? qgetenv(fallback) : value).trimmed();
}

bool walletReady(const AmmUiBackend& backend)
{
    return backend.isWalletOpen() && backend.walletStateReady();
}
}

AmmUiBackend::AmmUiBackend(QObject* parent)
    : AmmUiBackendSimpleSource(parent),
      m_registry(std::make_unique<RegistryLoader>()),
      m_portfolio(std::make_unique<WalletPortfolioService>()),
      m_networkProbe(std::make_unique<SequencerIdentityProbe>(this)),
      m_tokenIdl(resource(QStringLiteral(":/amm/idl/token-idl.json"))),
      m_ammIdl(resource(QStringLiteral(":/amm/idl/amm-idl.json")))
{
    setWalletStateReady(false);
    setAssets({});
    setAssetStatus(QStringLiteral("idle"));
    setAssetError({});
}

void AmmUiBackend::onContextReady()
{
    m_logos = &modules();
    m_wallet = std::make_unique<LogosWalletProvider>(m_logos);
    // The actor wallet estimates the actual reserve when it submits.
    m_walletController = std::make_unique<WalletController>(
        *m_wallet, QStringLiteral("AmmUI"), QStringLiteral("1"));
    const QString data = QString::fromStdString(instancePersistencePath());
    if (!data.isEmpty())
        m_registry->setCacheDir(data);
    migrateLegacyData();

    connect(m_networkProbe.get(), &SequencerIdentityProbe::snapshotChanged,
            this, [this]() {
                publishNetworkState();
                refreshPortfolio();
            });
    configureNetworkIdentity();

    // Whenever the known-tokens / known-pools snapshot refreshes: adopt the active
    // network's AMM program id on the module (empty ⇒ falls back to AMM_PROGRAM_ID)
    // so ops target that network without an env var, then bump registryRevision so QML
    // replicas re-fetch tokenList()/poolList()/resolveTokens().
    connect(m_registry.get(), &RegistryLoader::changed, this, [this]() {
        setSwapContextRevision(swapContextRevision() + 1);
        m_logos->amm_module.setAmmProgramId(QVariantMap{
            {QStringLiteral("ammProgramId"), m_registry->activeAmmProgramId()}});
        // Point ops at the active network's AMM instance by its config-PDA id
        // (empty ⇒ the module falls back to AMM_CONFIG_ID).
        m_logos->amm_module.setConfigId(QVariantMap{
            {QStringLiteral("configId"), m_registry->activeAmmConfigId()}});
        resetPortfolioPrograms();
        setNetworks(m_registry->networks());
        setActiveNetwork(m_registry->activeNetwork());
        setRegistryRevision(m_registry->revision());
        refreshPortfolio();
    });

    connect(m_registry.get(), &RegistryLoader::statusChanged, this, [this]() {
        setRegistryStatus(m_registry->status());
    });
    setRegistryStatus(m_registry->status());

    // Seed the configured registry URL from the persisted global setting so the
    // first refresh() and the config field both see it (AMM_REGISTRY_URL overrides).
    const QString configuredUrl = loadRegistryUrlSetting();
    setRegistryUrl(configuredUrl);
    m_registry->setConfiguredUrl(configuredUrl);

    connect(m_walletController.get(), &WalletController::stateChanged,
            this, &AmmUiBackend::syncWalletState);
    connect(m_walletController.get(), &WalletController::snapshotChanged,
            this, &AmmUiBackend::refreshPortfolio);
    syncWalletState();
    m_walletController->start();
    QTimer::singleShot(0, this, [this]() {
        setWalletStateReady(true);
        syncWalletState();
        // Load the registry once the event loop is running (the remote source
        // fetches asynchronously). The changed() handler adopts the selected
        // network's program id on the module.
        m_registry->refresh();
    });
}

AmmUiBackend::~AmmUiBackend() = default;

WalletAccountModel* AmmUiBackend::accountModel() const
{
    return m_walletController->accountModel();
}

QString AmmUiBackend::createNewDefault(QString password)
{
    const QPointer<AmmUiBackend> guard(this);
    const QString mnemonic = m_walletController->createDefaultWallet(password);
    if (!guard)
        return {};
    syncWalletState();
    return mnemonic;
}

QString AmmUiBackend::createNew(QString configPath, QString storagePath, QString password)
{
    const QPointer<AmmUiBackend> guard(this);
    const QString mnemonic =
        m_walletController->createWallet(configPath, storagePath, password);
    if (!guard)
        return {};
    syncWalletState();
    return mnemonic;
}

bool AmmUiBackend::openExisting()
{
    const bool opened = m_walletController->open();
    syncWalletState();
    return opened;
}

bool AmmUiBackend::openExistingWithPassword(QString password)
{
    const bool opened = m_walletController->open(password, true);
    syncWalletState();
    return opened;
}

void AmmUiBackend::cancelSync()
{
    m_walletController->cancelSync();
    syncWalletState();
}

void AmmUiBackend::disconnectWallet()
{
    m_walletController->disconnect();
    syncWalletState();
}

bool AmmUiBackend::setAccountAlias(QString accountId, QString alias)
{
    return m_walletController->setAccountAlias(accountId, alias);
}

bool AmmUiBackend::setPrimaryAccount(QString accountId)
{
    return m_walletController->setPrimaryAccount(accountId);
}

QString AmmUiBackend::createAccountPublic()
{
    return m_walletController->createAccount(true);
}

QString AmmUiBackend::createAccountPrivate()
{
    return m_walletController->createAccount(false);
}

void AmmUiBackend::refreshAccounts()
{
    m_walletController->refresh();
}

void AmmUiBackend::refreshBalances()
{
    m_walletController->refresh();
}

QString AmmUiBackend::getBalance(QString accountIdHex, bool isPublic)
{
    return m_walletController->balance(accountIdHex, isPublic);
}

void AmmUiBackend::syncWalletState()
{
    const WalletUiState& state = m_walletController->state();
    const WalletUiState previous = std::exchange(m_lastWalletState, state);

    setWalletStateReady(state.readyForReads());
    if (SwapConfirmation::walletContextChanged(previous, state)) {
        setSwapContextRevision(swapContextRevision() + 1);
    }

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
    setSyncError(state.syncError);
    setSyncStatus(state.syncStatus);
    setInitialSync(state.initialSync);
    setSyncProgressKnown(state.syncProgressKnown);
    setSyncCurrentBlock(state.syncCurrentBlock);
    setSyncTargetBlock(state.syncTargetBlock);
    setSyncRemainingBlocks(state.syncRemainingBlocks);
    setPrimaryAccountAddress(state.primaryAccountAddress);
    setPrimaryAccountName(state.primaryAccountName);

    syncPortfolioNetwork(previous, state);

    // A successful sync emits snapshotChanged after stateChanged. Failed or
    // pending syncs must clear the presentation without waiting for a snapshot.
    if (previous.syncStatus != state.syncStatus && state.syncStatus != QStringLiteral("ready"))
        refreshPortfolio();
}

bool AmmUiBackend::setFeePayer(QString accountId)
{
    return m_walletController->setFeePayer(accountId);
}

// Every submit needs this app's wallet open (its lock is authoritative even though the
// shared wallet may remain open elsewhere) and a funded fee payer, since LEZ charges
// public transactions. Empty when clear to submit.
QVariantMap AmmUiBackend::submitBlocked() const
{
    const QString error = !walletReady(*this) ? QStringLiteral("wallet_unavailable")
        : m_walletController->state().feePayerId.isEmpty() ? QStringLiteral("fee_payer_required")
        : QString();
    if (error.isEmpty())
        return {};
    return QVariantMap {
        { QStringLiteral("status"), QStringLiteral("error") },
        { QStringLiteral("error"), error },
    };
}

QVariantMap AmmUiBackend::withFeePayer(QVariantMap request) const
{
    request.insert(QStringLiteral("feePayerId"), m_walletController->state().feePayerId);
    return request;
}

QVariantMap AmmUiBackend::resolvePoolAccount(QString defAHex, QString defBHex)
{
    return m_logos->amm_module.resolvePoolAccount(defAHex, defBHex);
}

void AmmUiBackend::configureNetworkIdentity()
{
    const QString networkId = environmentValue(WALLET_NETWORK_ENV, LEGACY_NETWORK_ENV);
    const QString devnetConfig = environmentValue(
        WALLET_DEVNET_FILE_ENV, LEGACY_DEVNET_FILE_ENV);
    const auto settings = SequencerNetworkSettingsLoader::load(networkId, devnetConfig);
    if (!settings) {
        qWarning() << "AmmUiBackend: shared network identity configuration is unavailable";
        m_networkProbe->clearConfiguration();
        return;
    }

    SequencerIdentityProbe::Request request;
    if (settings->identityMethod == SequencerIdentityMethod::ChannelId) {
        request.method = QStringLiteral("getChannelId");
        request.identityFromResult = SequencerIdentityProbe::stringIdentity;
    } else {
        request.method = QStringLiteral("getBlock");
        request.params = QJsonArray { 10 };
        request.identityFromResult = SequencerIdentityProbe::checkpointBlockHash;
    }
    m_networkProbe->configure(settings->context, std::move(request));
}

bool AmmUiBackend::resolveProgramIds()
{
    if (!m_tokenProgramIdCache.isEmpty())
        return true;
    const QVariantMap config = m_logos->amm_module.configAccount();
    if (config.value(QStringLiteral("status")).toString() != QStringLiteral("ok"))
        return false;
    const QString amm = m_logos->lez_core.account_id_from_base58(
        config.value(QStringLiteral("ammProgramId")).toString());
    const QString token = m_logos->lez_core.account_id_from_base58(
        config.value(QStringLiteral("tokenProgramId")).toString());
    if (amm.isEmpty() || token.isEmpty())
        return false;
    m_portfolio->registerProgram(amm.toLower(), QStringLiteral("AMM"), m_ammIdl);
    m_tokenProgramIdCache = token.toLower();
    return true;
}

QVariantList AmmUiBackend::portfolioDefinitions(const QStringList& tokenIds)
{
    // Holdings come from the same wallet snapshot as the account model. Ask the
    // module for definitions only, with no second read of the wallet.
    return m_logos->amm_module.resolveTokens(
        QVariantMap{{QStringLiteral("tokenIds"), tokenIds}}, false);
}

void AmmUiBackend::publishNetworkState()
{
    const SequencerNetworkSnapshot& network = m_networkProbe->snapshot();
    setWalletNetwork(network.id);
    setNetworkStatus(network.status);
    setNetworkFingerprint(network.fingerprint);
}

void AmmUiBackend::refreshPortfolio()
{
    const auto clearPortfolio = [this](const QString& status, const QString& error = {}) {
        WalletPortfolioResult result;
        result.status = status;
        result.error = error;
        applyPortfolio(std::move(result));
    };
    const WalletUiState& walletState = m_walletController->state();
    if (!walletState.isWalletOpen) {
        clearPortfolio(QStringLiteral("idle"));
        return;
    }
    if (walletState.syncStatus == QStringLiteral("error")) {
        // The controller retains its last successful snapshot after a failed
        // sync. Do not publish those cached balances as current holdings.
        clearPortfolio(QStringLiteral("error"), walletState.syncError);
        return;
    }

    const QString networkStatus = walletState.syncStatus == QStringLiteral("ready")
        ? m_networkProbe->snapshot().status : QStringLiteral("loading");
    if (networkStatus != QStringLiteral("ready")) {
        clearPortfolio(QStringLiteral("blocked"), networkStatus);
        return;
    }
    if (m_tokenIdl.isEmpty()) {
        clearPortfolio(QStringLiteral("error"), QStringLiteral("token_idl_missing"));
        return;
    }
    const QStringList tokenIds = knownTokenIds();
    if (!resolveProgramIds()) {
        clearPortfolio(QStringLiteral("blocked"), QStringLiteral("config_missing"));
        return;
    }

    WalletPortfolioRequest request(m_walletController->snapshot());
    request.tokenDefinitionIds = tokenIds;
    if (!tokenIds.isEmpty())
        request.tokens = portfolioDefinitions(tokenIds);
    request.tokenProgramId = m_tokenProgramIdCache;
    request.tokenIdl = m_tokenIdl;
    setAssetStatus(QStringLiteral("loading"));
    setAssetError({});
    applyPortfolio(m_portfolio->refresh(request));
}

void AmmUiBackend::applyPortfolio(WalletPortfolioResult result)
{
    m_walletController->applyAccountPresentations(result.presentations);
    setAssets(std::move(result.assets));
    setAssetStatus(result.status);
    setAssetError(result.error);
}

void AmmUiBackend::resetPortfolioPrograms()
{
    m_tokenProgramIdCache.clear();
    m_portfolio = std::make_unique<WalletPortfolioService>();
}

void AmmUiBackend::syncPortfolioNetwork(const WalletUiState& previous, const WalletUiState& state)
{
    // A restarted devnet can reuse the URL while serving another channel.
    if (previous.sequencerAddress != state.sequencerAddress
        || (previous.isWalletOpen && !state.isWalletOpen))
        resetPortfolioPrograms();
    m_networkProbe->setEndpoint(QUrl(state.sequencerAddress));
    m_networkProbe->setSequencerAvailable(
        state.isWalletOpen && !state.initialSync && !state.sequencerAddress.isEmpty());
    m_networkProbe->setReachable(state.sequencerReachable);
    m_networkProbe->start();
}

QVariantMap AmmUiBackend::configAccount()
{
    return m_logos->amm_module.configAccount();
}

QVariantMap AmmUiBackend::transferOwnership(QVariantMap request)
{
    // Submit guard — this app's wallet-open state is authoritative even though the shared
    // wallet may remain open elsewhere (same guard as createPool / the swaps).
    if (const QVariantMap blocked = submitBlocked(); !blocked.isEmpty())
        return blocked;

    // No balance refresh — transferring admin authority doesn't touch token balances.
    return m_logos->amm_module.transferOwnership(withFeePayer(request));
}

QVariantMap AmmUiBackend::createPriceObservations(QVariantMap request)
{
    if (const QVariantMap blocked = submitBlocked(); !blocked.isEmpty())
        return blocked;
    // Oracle setup doesn't touch token balances — no refresh.
    return m_logos->amm_module.createPriceObservations(withFeePayer(request));
}

QVariantMap AmmUiBackend::createOraclePriceAccount(QVariantMap request)
{
    if (const QVariantMap blocked = submitBlocked(); !blocked.isEmpty())
        return blocked;
    return m_logos->amm_module.createOraclePriceAccount(withFeePayer(request));
}

QString AmmUiBackend::swapExactInput(QString defAHex, QString defBHex, QString userInputHoldingHex,
                                      QString userOutputHoldingHex, QString amountInDecimal,
                                      QString minOutDecimal, QString deadlineDecimal)
{
    // This app's connected state is the authoritative submit guard. disconnectWallet()
    // only locks this UI and leaves the shared lez_core wallet open (another
    // app may keep it open, or this app opened-then-disconnected), and the QML submit path
    // doesn't check isWalletOpen — so without this a swap could sign/submit while the UI
    // shows "Connect".
    if (!walletReady(*this) || m_walletController->state().feePayerId.isEmpty())
        return {};

    const QString txHash = m_logos->amm_module.swapExactInput(
        defAHex, defBHex, userInputHoldingHex, userOutputHoldingHex,
        amountInDecimal, minOutDecimal, deadlineDecimal,
        m_walletController->state().feePayerId);
    if (!txHash.isEmpty())
        refreshBalances();
    return txHash;
}

QVariantMap AmmUiBackend::swapExactInQuote(QString tokenInHex, QString tokenOutHex,
                                            QString amountInDecimal, int slippageBps)
{
    // Read-only preview — no wallet guard. The module reads the pool and prices
    // the swap server-side; the returned envelope orients reserves and computes
    // expectedOut/minReceived/priceImpact via the same formula the chain uses.
    return m_logos->amm_module.swapExactInQuote(
        tokenInHex, tokenOutHex, amountInDecimal, slippageBps);
}

QVariantMap AmmUiBackend::swapExactOutQuote(QString tokenInHex, QString tokenOutHex,
                                             QString amountOutDecimal, int slippageBps)
{
    // Read-only preview — the exact-output counterpart of swapExactInQuote:
    // prices the input required for a desired output and its slippage ceiling.
    return m_logos->amm_module.swapExactOutQuote(
        tokenInHex, tokenOutHex, amountOutDecimal, slippageBps);
}

QString AmmUiBackend::swapExactOutput(QString defAHex, QString defBHex, QString userInputHoldingHex,
                                       QString userOutputHoldingHex, QString amountOutDecimal,
                                       QString maxInDecimal, QString deadlineDecimal)
{
    // Same synchronized-state submit guard as swapExactInput — this app's lock is
    // authoritative even though the shared wallet may remain open elsewhere.
    if (!walletReady(*this) || m_walletController->state().feePayerId.isEmpty())
        return {};

    const QString txHash = m_logos->amm_module.swapExactOutput(
        defAHex, defBHex, userInputHoldingHex, userOutputHoldingHex,
        amountOutDecimal, maxInDecimal, deadlineDecimal,
        m_walletController->state().feePayerId);
    if (!txHash.isEmpty())
        refreshBalances();
    return txHash;
}

QVariantMap AmmUiBackend::confirmedSwap(QVariantMap request)
{
    return SwapConfirmation::submit(request, swapContextRevision(), walletReady(*this),
        [this](const SwapConfirmation::Request& confirmed) {
            if (confirmed.mode == QStringLiteral("swap-exact-input")) {
                return swapExactInput(confirmed.input, confirmed.output,
                    confirmed.inputHolding, confirmed.outputHolding,
                    confirmed.amount, confirmed.bound, confirmed.deadline);
            }
            return swapExactOutput(confirmed.input, confirmed.output,
                confirmed.inputHolding, confirmed.outputHolding,
                confirmed.amount, confirmed.bound, confirmed.deadline);
        });
}

QVariantList AmmUiBackend::tokenList()
{
    // Read the already-published RegistryLoader snapshot, not its source. Local
    // files, fetched registry and disk cache share this path; metadata is not
    // checked against chain state here. See the .rep for precedence/trust limits.
    // QML re-fetches this snapshot when registryRevision changes.
    return m_registry->tokens();
}

void AmmUiBackend::refreshRegistry()
{
    // Manual re-load of the known-tokens/known-pools source. The loader bumps
    // registryRevision and the UI re-fetches the lists.
    m_registry->refresh();
}

void AmmUiBackend::selectNetwork(QString id)
{
    // The loader re-filters the loaded registry and emits changed(), which adopts
    // the new program id, updates activeNetwork, and bumps registryRevision.
    m_registry->selectNetwork(id);
}

void AmmUiBackend::saveRegistryUrl(QString url)
{
    // Persist the user's registry URL (global setting), publish it to the config
    // field, and re-load from it. AMM_REGISTRY_URL still overrides on refresh().
    const QString trimmed = url.trimmed();
    storeRegistryUrlSetting(trimmed);
    setRegistryUrl(trimmed);
    m_registry->setConfiguredUrl(trimmed);
    m_registry->refresh();
}

QString AmmUiBackend::loadRegistryUrlSetting() const
{
    return QSettings(QString::fromLatin1(SETTINGS_ORG), QString::fromLatin1(SETTINGS_APP))
        .value(QString::fromLatin1(REGISTRY_URL_KEY))
        .toString();
}

void AmmUiBackend::storeRegistryUrlSetting(const QString& url) const
{
    QSettings settings(QString::fromLatin1(SETTINGS_ORG), QString::fromLatin1(SETTINGS_APP));
    if (url.isEmpty())
        settings.remove(QString::fromLatin1(REGISTRY_URL_KEY));
    else
        settings.setValue(QString::fromLatin1(REGISTRY_URL_KEY), url);
}

QVariantMap AmmUiBackend::createPoolQuote(QVariantMap request)
{
    // Read-only create-pool preview — no wallet guard. The module prices the opening
    // LP and price server-side from the two deposit amounts.
    return m_logos->amm_module.createPoolQuote(request);
}

QVariantMap AmmUiBackend::addLiquidityQuote(QVariantMap request)
{
    // Read-only add-liquidity preview — no wallet guard. The module reads the pool and
    // ratio-matches the deposit server-side from the two max amounts.
    return m_logos->amm_module.addLiquidityQuote(request);
}

QVariantMap AmmUiBackend::removeLiquidityQuote(QVariantMap request)
{
    // Read-only remove-liquidity preview — no wallet guard, mirroring the add quote.
    // The module reads the pool and runs the guest's floor(reserve*lp/supply) math.
    return m_logos->amm_module.removeLiquidityQuote(request);
}

QVariantList AmmUiBackend::tokenHoldings()
{
    // Read-only list of the wallet's token holdings for the account selector. Gated
    // by this app's synchronized wallet state (a closed wallet has nothing to list).
    return m_logos->amm_module.tokenHoldings(walletReady(*this));
}

QVariantList AmmUiBackend::poolList()
{
    // Read the already-published RegistryLoader snapshot, with the same sources
    // and trust limits as tokenList(). Pool labels and ids are source-provided;
    // this slot performs no file/network/chain read.
    return m_registry->pools();
}

QVariantList AmmUiBackend::feeTiers()
{
    // Pure, input-free enumeration of the AMM's supported fee tiers (raw bps) —
    // no wallet or module connection state involved.
    return m_logos->amm_module.feeTiers();
}

QVariantList AmmUiBackend::resolveTokens()
{
    // The app owns the token set: the current registry token snapshot and the user's
    // persisted custom ids — the same "known list" shape the swap side shows. Tokens the
    // wallet merely holds are NOT auto-listed here; to provide liquidity with an unlisted
    // token the user adds it by id (addCustomToken). The module still annotates
    // holdingId/balance for whichever of these ids the wallet does hold.
    const bool wallet_open = walletReady(*this);

    const QVariantList configured = m_registry->tokens();
    QVariantMap request;
    request.insert(QStringLiteral("tokenIds"), knownTokenIds());
    QVariantList rows = m_logos->amm_module.resolveTokens(request, wallet_open);

    // The module resolves on-chain fields (definitionId/name/holding/balance) but
    // not the source-provided UI-only `symbol` in the registry snapshot. Re-attach it so
    // the liquidity token picker derives the same colored avatars as the swap side
    // (TokenVisuals derives color/letter from the symbol). Custom ids not in the
    // config keep no symbol; the picker falls back to the name for those.
    for (QVariant& row : rows) {
        QVariantMap token = row.toMap();
        if (!token.value(QStringLiteral("symbol")).toString().isEmpty()) {
            row = token;
            continue;
        }
        const QString id = token.value(QStringLiteral("definitionId")).toString();
        for (const QVariant& entry : configured) {
            const QVariantMap cfg = entry.toMap();
            if (cfg.value(QStringLiteral("definitionId")).toString() == id) {
                token.insert(QStringLiteral("symbol"), cfg.value(QStringLiteral("symbol")));
                if (token.value(QStringLiteral("name")).toString().isEmpty())
                    token.insert(QStringLiteral("name"), cfg.value(QStringLiteral("name")));
                break;
            }
        }
        row = token;
    }
    return rows;
}

QVariantMap AmmUiBackend::addCustomToken(QString tokenId)
{
    const QString id = tokenId.trimmed();
    if (id.isEmpty())
        return QVariantMap{{QStringLiteral("ok"), false},
                           {QStringLiteral("error"), QStringLiteral("unresolved")}};

    // Validate before persisting: resolve just this id and keep it only if it is a
    // real fungible token (a non-fungible / unreadable id yields no row).
    QVariantMap probe;
    probe.insert(QStringLiteral("tokenIds"), QVariantList{id});
    const QVariantList rows = m_logos->amm_module.resolveTokens(probe, walletReady(*this));
    if (rows.isEmpty())
        return QVariantMap{{QStringLiteral("ok"), false},
                           {QStringLiteral("error"), QStringLiteral("unresolved")}};

    const QVariantMap token = rows.first().toMap();
    const QString canonicalId = token.value(QStringLiteral("definitionId")).toString();
    if (canonicalId.isEmpty())
        return QVariantMap{{QStringLiteral("ok"), false},
                           {QStringLiteral("error"), QStringLiteral("unresolved")}};

    QStringList custom = loadCustomTokenIds();
    if (!custom.contains(canonicalId)) {
        custom.append(canonicalId);
        if (!saveCustomTokenIds(custom))
            return QVariantMap{{QStringLiteral("ok"), false},
                               {QStringLiteral("error"), QStringLiteral("backend_error")}};
        refreshPortfolio();
    }
    return QVariantMap{{QStringLiteral("ok"), true}, {QStringLiteral("token"), token}};
}

QString AmmUiBackend::customTokenStorePath() const
{
    // A dedicated store path via CUSTOM_TOKEN_CONFIG (akin to the module's env-configured
    // TOKENS_CONFIG). Otherwise the module's data folder, or a fixed dot-dir under HOME
    // when it has none. Persistence must never silently no-op on an empty path.
    const QByteArray env = qgetenv("CUSTOM_TOKEN_CONFIG");
    if (!env.isEmpty())
        return QString::fromLocal8Bit(env);
    const QString data = QString::fromStdString(instancePersistencePath());
    const QString dir = !data.isEmpty()
        ? data
        : QDir(QDir::homePath()).filePath(QStringLiteral(".logos-amm"));
    return QDir(dir).filePath(QStringLiteral("amm-custom-tokens.json"));
}

void AmmUiBackend::migrateLegacyData()
{
    const QString legacy = LegacyData::uiHostDir();
    if (legacy.isEmpty())
        return;
    if (qEnvironmentVariableIsEmpty("CUSTOM_TOKEN_CONFIG"))
        LegacyData::copyOnce(QDir(legacy).filePath(QStringLiteral("amm-custom-tokens.json")),
                             customTokenStorePath());
    // The loader still checks the cached URL against the configured one.
    LegacyData::copyOnce(QDir(legacy).filePath(QStringLiteral("amm-registry-cache.json")),
                         m_registry->cachePath());
}

QStringList AmmUiBackend::loadCustomTokenIds() const
{
    const QString path = customTokenStorePath();
    if (path.isEmpty())
        return {};
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly))
        return {};
    const QByteArray bytes = file.readAll();
    file.close();

    QJsonParseError error{};
    const QJsonDocument doc = QJsonDocument::fromJson(bytes, &error);
    if (error.error != QJsonParseError::NoError || !doc.isArray())
        return {};

    QStringList ids;
    for (const QJsonValue& value : doc.array()) {
        const QString id = value.toString().trimmed();
        if (!id.isEmpty() && !ids.contains(id))
            ids.append(id);
    }
    return ids;
}

QStringList AmmUiBackend::knownTokenIds() const
{
    QStringList ids;
    for (const QVariant& entry : m_registry->tokens()) {
        const QString id = entry.toMap().value(QStringLiteral("definitionId")).toString();
        if (!id.isEmpty() && !ids.contains(id))
            ids.append(id);
    }
    for (const QString& id : loadCustomTokenIds()) {
        if (!ids.contains(id))
            ids.append(id);
    }
    return ids;
}

bool AmmUiBackend::saveCustomTokenIds(const QStringList& ids) const
{
    const QString path = customTokenStorePath();
    if (path.isEmpty()) {
        qWarning() << "AmmUiBackend: no custom-token store path; not persisting custom tokens";
        return false;
    }
    QDir().mkpath(QFileInfo(path).absolutePath());

    QJsonArray array;
    for (const QString& id : ids)
        array.append(id);

    QFile file(path);
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
        qWarning() << "AmmUiBackend: cannot write custom-token store" << path << file.errorString();
        return false;
    }
    file.write(QJsonDocument(array).toJson(QJsonDocument::Compact));
    file.close();
    return true;
}

QVariantMap AmmUiBackend::createPool(QVariantMap request)
{
    // Same synchronized-state submit guard as the swaps — this app's lock is
    // authoritative even though the shared wallet may remain open elsewhere.
    if (const QVariantMap blocked = submitBlocked(); !blocked.isEmpty())
        return blocked;

    // The caller supplies the fresh LP holding in the request; the backend forwards to
    // the module (it creates no wallet accounts) and refreshes balances on a successful
    // submit.
    const QVariantMap result = m_logos->amm_module.createPool(withFeePayer(request));
    if (result.value(QStringLiteral("status")).toString() == QStringLiteral("ok")
        && !result.value(QStringLiteral("transactionId")).toString().isEmpty())
        refreshBalances();
    return result;
}

QVariantMap AmmUiBackend::addLiquidity(QVariantMap request)
{
    // Same synchronized-state submit guard as createPool — this app's lock is authoritative
    // even though the shared wallet may remain open elsewhere.
    if (const QVariantMap blocked = submitBlocked(); !blocked.isEmpty())
        return blocked;

    // The caller supplies the fresh LP holding in the request; the backend forwards to the
    // module (it creates no wallet accounts) and refreshes balances on a successful submit.
    const QVariantMap result = m_logos->amm_module.addLiquidity(
        withFeePayer(request), nullptr, Timeout(120000));
    if (result.value(QStringLiteral("status")).toString() == QStringLiteral("ok")
        && !result.value(QStringLiteral("transactionId")).toString().isEmpty())
        refreshBalances();
    return result;
}

QVariantMap AmmUiBackend::removeLiquidity(QVariantMap request)
{
    // Same connected-state submit guard as createPool/addLiquidity — this app's lock is
    // authoritative even though the shared wallet may remain open elsewhere.
    if (const QVariantMap blocked = submitBlocked(); !blocked.isEmpty())
        return blocked;

    // Every account involved already exists (the LP holding is burned from, the token
    // holdings receive), so unlike the add path there is nothing to create first —
    // forward and refresh balances once the withdrawal lands.
    const QVariantMap result = m_logos->amm_module.removeLiquidity(withFeePayer(request));
    if (result.value(QStringLiteral("status")).toString() == QStringLiteral("ok")
        && !result.value(QStringLiteral("transactionId")).toString().isEmpty())
        refreshBalances();
    return result;
}
