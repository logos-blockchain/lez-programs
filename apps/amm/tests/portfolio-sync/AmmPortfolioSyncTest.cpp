#include <memory>
#include <utility>
#include <QJsonObject>
#include <QSettings>
#include <QTemporaryDir>
#include <QtTest>
#include "FakeWalletProvider.h"
#include "WalletController.h"
#include "WalletPortfolioService.h"

namespace {
const QString DEFINITION(64, QLatin1Char('a'));
const QString HOLDING(64, QLatin1Char('b'));
const QString PROGRAM(64, QLatin1Char('c'));
WalletSnapshot snapshot(const QString& balance)
{
    WalletSnapshot result;
    WalletAccountRead account;
    account.accountId = HOLDING;
    account.status = QStringLiteral("ok");
    account.balanceHex = QString(32, QLatin1Char('0'));
    account.actorStates = {{ PROGRAM, balance }};
    result.publicAccountReads.append(account);
    WalletAccount holding;
    holding.address = HOLDING;
    holding.balance = QStringLiteral("0");
    holding.readStatus = QStringLiteral("ok");
    holding.programOwner = PROGRAM;
    result.accounts.append(holding);
    return result;
}
}

WalletDecodeResult WalletIdlDecoder::decode(const QByteArray&,
                                            const QVector<WalletActorRead>& reads)
{
    WalletDecodeResult result;
    result.status = QStringLiteral("ok");
    for (const WalletActorRead& read : reads) {
        WalletDecodedAccount item;
        item.id = read.accountId;
        item.status = QStringLiteral("decoded");
        item.typeName = QStringLiteral("TokenHolding");
        item.value = QJsonObject {
            { QStringLiteral("definition_id"), DEFINITION },
            { QStringLiteral("balance"), read.dataHex },
        };
        item.accountIds.insert(DEFINITION, DEFINITION);
        result.accounts.append(item);
    }
    return result;
}

struct ReadyNetworkProbe {
    struct Snapshot { QString status = QStringLiteral("ready"); } result;
    const Snapshot& snapshot() const { return result; }
    void setEndpoint(const QUrl& url) { endpoint = url; }
    void setSequencerAvailable(bool enabled) { available = enabled; }
    void setReachable(bool) {}
    void start() {}
    QUrl endpoint;
    bool available = false;
};

// Only QtRO properties, the registry and the network probe are represented here.
// The portfolio methods below are extracted verbatim from AmmUiBackend.cpp.
class AmmUiBackend : public QObject {
public:
    explicit AmmUiBackend(FakeWalletProvider& provider)
        : m_walletController(std::make_unique<WalletController>(
              provider, QStringLiteral("AmmPortfolioSyncTest"))),
          m_portfolio(std::make_unique<WalletPortfolioService>()),
          m_networkProbe(std::make_unique<ReadyNetworkProbe>())
    {
        connect(m_walletController.get(), &WalletController::stateChanged,
                this, [this]() {
                    if (m_walletController->state().syncStatus != QStringLiteral("ready"))
                        refreshPortfolio();
                });
        connect(m_walletController.get(), &WalletController::snapshotChanged,
                this, &AmmUiBackend::refreshPortfolio);
    }
    void refreshPortfolio();
    void resetPortfolioPrograms();
    void syncPortfolioNetwork(const WalletUiState& previous, const WalletUiState& state);
    void applyPortfolio(WalletPortfolioResult result);
    QStringList knownTokenIds() const { return configuredTokenIds; }
    bool resolveProgramIds() { ++resolveProgramCalls; return true; }
    QVariantList portfolioDefinitions(const QStringList& tokenIds)
    {
        ++resolveTokenCalls;
        lastTokenIds = tokenIds;
        return { QVariantMap {
            { QStringLiteral("definitionId"), DEFINITION },
            { QStringLiteral("definitionIdHex"), DEFINITION },
            { QStringLiteral("name"), QStringLiteral("Test") },
        } };
    }
    void setAssets(QVariantList rows) { assets = std::move(rows); }
    void setAssetStatus(QString status)
    {
        publishedStatuses.append(status);
        assetStatus = std::move(status);
    }
    void setAssetError(QString error) { assetError = std::move(error); }
    std::unique_ptr<WalletController> m_walletController;
    std::unique_ptr<WalletPortfolioService> m_portfolio;
    std::unique_ptr<ReadyNetworkProbe> m_networkProbe;
    QStringList configuredTokenIds{ DEFINITION };
    QStringList lastTokenIds;
    QString m_tokenProgramIdCache = PROGRAM;
    QByteArray m_tokenIdl = QByteArrayLiteral("fixture-token-idl");
    QVariantList assets;
    QString assetStatus;
    QString assetError;
    QStringList publishedStatuses;
    int resolveProgramCalls = 0;
    int resolveTokenCalls = 0;
};
#include "portfolio-methods.inc"

class AmmPortfolioSyncTest : public QObject {
    Q_OBJECT
private slots:
    void sameEndpointReconnectInvalidatesNetworkAndPrograms()
    {
        FakeWalletProvider provider;
        AmmUiBackend backend(provider);
        WalletUiState open;
        open.isWalletOpen = true;
        open.sequencerAddress = QStringLiteral("http://127.0.0.1:3040");
        WalletUiState closed = open;
        closed.isWalletOpen = false;
        backend.syncPortfolioNetwork(closed, open);
        QVERIFY(backend.m_networkProbe->available);
        backend.syncPortfolioNetwork(open, closed);
        QVERIFY(!backend.m_networkProbe->available);
        QVERIFY(backend.m_tokenProgramIdCache.isEmpty());
        QCOMPARE(backend.m_networkProbe->endpoint, QUrl(open.sequencerAddress));
        backend.syncPortfolioNetwork(closed, open);
        QVERIFY(backend.m_networkProbe->available);
    }

    void emptyRegistryStillDecodesUnlistedHoldings()
    {
        QTemporaryDir settings;
        QVERIFY(settings.isValid());
        QSettings::setPath(QSettings::NativeFormat, QSettings::UserScope, settings.path());
        qputenv("LEE_WALLET_HOME_DIR", settings.path().toLocal8Bit());
        FakeWalletProvider provider;
        provider.connectResult.snapshot = snapshot(QStringLiteral("25"));
        AmmUiBackend backend(provider);
        backend.configuredTokenIds.clear();
        QVERIFY(backend.m_walletController->open());
        QCOMPARE(backend.resolveTokenCalls, 0);
        QVERIFY(backend.assets.isEmpty());
        const auto* model = backend.m_walletController->accountModel();
        const auto index = model->index(model->indexOf(HOLDING));
        QCOMPARE(model->data(index, WalletAccountModel::AccountTypeRole).toString(),
                 QStringLiteral("TokenHolding"));
    }

    void failedSyncCannotPublishCachedBalances()
    {
        QTemporaryDir settings;
        QVERIFY(settings.isValid());
        QSettings::setPath(QSettings::NativeFormat, QSettings::UserScope, settings.path());
        qputenv("LEE_WALLET_HOME_DIR", settings.path().toLocal8Bit());
        FakeWalletProvider provider;
        provider.connectResult.snapshot = snapshot(QStringLiteral("25"));
        AmmUiBackend backend(provider);
        QVERIFY(backend.m_walletController->open());
        QCOMPARE(backend.assetStatus, QStringLiteral("ready"));
        QCOMPARE(backend.lastTokenIds, QStringList{ DEFINITION });
        QCOMPARE(backend.assets.size(), 1);
        QCOMPARE(backend.assets.first().toMap().value(QStringLiteral("balance")).toString(),
                 QStringLiteral("25"));

        const auto* model = backend.m_walletController->accountModel();
        const auto holdingRole = [model](WalletAccountModel::Role role) {
            return model->data(model->index(model->indexOf(HOLDING)), role).toString();
        };
        QCOMPARE(holdingRole(WalletAccountModel::AccountTypeRole), QStringLiteral("TokenHolding"));
        backend.m_networkProbe->result.status = QStringLiteral("network_mismatch");
        const int programCalls = backend.resolveProgramCalls;
        backend.refreshPortfolio();
        QCOMPARE(backend.resolveProgramCalls, programCalls);
        QCOMPARE(backend.assetError, QStringLiteral("network_mismatch"));
        QVERIFY(backend.assets.isEmpty());
        QVERIFY(holdingRole(WalletAccountModel::DecodedDataRole).isEmpty());
        QCOMPARE(holdingRole(WalletAccountModel::SectionRole), QStringLiteral("advanced"));
        backend.m_networkProbe->result.status = QStringLiteral("ready");
        backend.refreshPortfolio();
        QVERIFY(!holdingRole(WalletAccountModel::DecodedDataRole).isEmpty());

        provider.deferAsync = true;
        backend.m_walletController->refresh();
        QCOMPARE(backend.assetStatus, QStringLiteral("ready"));
        const int resolved = backend.resolveTokenCalls;
        provider.snapshotResult.failure = WalletFailure::ReadFailed;
        // The controller keeps the last good snapshot during transient failures.
        for (int attempt = 0; attempt < 2; ++attempt) {
            provider.finishSnapshot();
            QCOMPARE(backend.assetStatus, QStringLiteral("ready"));
            backend.m_walletController->refresh();
        }
        provider.finishSnapshot();
        QCOMPARE(backend.m_walletController->state().syncStatus, QStringLiteral("error"));
        QVERIFY(backend.m_walletController->snapshot().ok());
        QCOMPARE(backend.assetStatus, QStringLiteral("error"));
        QCOMPARE(backend.assetError, QStringLiteral("read_failed"));
        QVERIFY(backend.assets.isEmpty());
        QVERIFY(holdingRole(WalletAccountModel::AccountTypeRole).isEmpty());
        QCOMPARE(backend.resolveTokenCalls, resolved);

        // Registry changes and identity-probe signals reenter this same method.
        backend.refreshPortfolio();
        backend.refreshPortfolio();
        QCOMPARE(backend.assetStatus, QStringLiteral("error"));
        QCOMPARE(backend.assetError, QStringLiteral("read_failed"));
        QVERIFY(backend.assets.isEmpty());
        QCOMPARE(backend.resolveTokenCalls, resolved);

        provider.snapshotResult = snapshot(QStringLiteral("30"));
        backend.m_walletController->refresh();
        QCOMPARE(backend.assetStatus, QStringLiteral("blocked"));
        auto supersededRefresh = std::move(provider.pendingSnapshotCallback);
        QVERIFY(supersededRefresh);
        provider.createAccountResult.accountId = QString(64, QLatin1Char('d'));
        provider.createAccountResult.snapshot = snapshot(QStringLiteral("25"));
        WalletAccount created;
        created.address = provider.createAccountResult.accountId;
        created.balance = QStringLiteral("0");
        created.readStatus = QStringLiteral("ok");
        created.programOwner = QString(64, QLatin1Char('0'));
        provider.createAccountResult.snapshot.accounts.append(created);
        provider.snapshotResult.accounts.append(created);
        WalletAccountRead createdRead;
        createdRead.accountId = created.address;
        createdRead.status = created.readStatus;
        provider.createAccountResult.snapshot.publicAccountReads.append(createdRead);
        provider.snapshotResult.publicAccountReads.append(createdRead);
        backend.publishedStatuses.clear();
        QCOMPARE(backend.m_walletController->createAccount(true), created.address);
        QCOMPARE(backend.m_walletController->state().syncStatus, QStringLiteral("syncing"));
        QCOMPARE(backend.assetStatus, QStringLiteral("blocked"));
        QVERIFY(!backend.publishedStatuses.contains(QStringLiteral("ready")));
        QVERIFY(provider.pendingSnapshotCallback);
        supersededRefresh(snapshot(QStringLiteral("99")));
        QCOMPARE(backend.assetStatus, QStringLiteral("blocked"));
        QVERIFY(backend.assets.isEmpty());
        provider.finishSnapshot();
        QCOMPARE(backend.assetStatus, QStringLiteral("ready"));
        QVERIFY(backend.assetError.isEmpty());
        QCOMPARE(backend.assets.size(), 1);
        QCOMPARE(backend.assets.first().toMap().value(QStringLiteral("balance")).toString(),
                 QStringLiteral("30"));

        backend.m_walletController->disconnect();
        QCOMPARE(backend.assetStatus, QStringLiteral("idle"));
        QVERIFY(backend.assetError.isEmpty());
        QVERIFY(backend.assets.isEmpty());
    }
};
QTEST_GUILESS_MAIN(AmmPortfolioSyncTest)
#include "AmmPortfolioSyncTest.moc"
