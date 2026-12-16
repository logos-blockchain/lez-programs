#pragma once

#include <QObject>
#include <QString>
#include <QStringList>

#include "WalletProvider.h"

class QNetworkAccessManager;
class QTimer;
class WalletAccountModel;

struct WalletUiState {
    // Changes on connection lifecycle and observed account-identity changes.
    // The shared core exposes no notification for unobserved external restores.
    quint64 sessionRevision = 0;
    bool isWalletOpen = false;
    bool walletExists = false;
    QString configPath;
    QString storagePath;
    QString walletHome;
    int lastSyncedBlock = 0;
    int currentBlockHeight = 0;
    bool syncProgressKnown = false;
    int syncCurrentBlock = 0;
    int syncTargetBlock = 0;
    int syncRemainingBlocks = 0;
    bool initialSync = false;
    QString sequencerAddress;
    bool sequencerReachable = true;
    // The funded public account that pays transaction fees (LEZ charges public
    // transactions). Empty when the wallet is closed or no account is funded.
    QString feePayerId;
    QString syncStatus = QStringLiteral("closed");
    QString syncError;

    bool canSubmit() const
    {
        return isWalletOpen && !initialSync;
    }

    // Whether reads that don't need the wallet (quotes, pool lookups) may run: not while it
    // opens or first syncs. A locked wallet is "closed", so it doesn't hold them up.
    bool readyForReads() const
    {
        return syncStatus == QStringLiteral("ready")
            || syncStatus == QStringLiteral("closed")
            || (isWalletOpen && !initialSync);
    }
};

class WalletController final : public QObject {
    Q_OBJECT

public:
    // The provider must outlive the controller.
    explicit WalletController(WalletProvider& wallet,
                              QString settingsApplication,
                              QString minimumFeeBalance = QLatin1String(MIN_FEE_RESERVE),
                              QObject* parent = nullptr);
    ~WalletController() override;

    WalletAccountModel* accountModel() const { return m_accountModel; }
    const WalletUiState& state() const { return m_state; }

    void start();
    QString createAccount(bool isPublic);
    void refresh();
    QString balance(const QString& accountId, bool isPublic);
    // Selects the fee payer; only a funded public wallet account is accepted.
    // The choice persists per app across restarts.
    bool setFeePayer(const QString& accountId);
    QString createDefaultWallet(const QString& password);
    QString createWallet(const QString& configPath,
                         const QString& storagePath,
                         const QString& password);
    bool open(const QString& password = {}, bool requirePasswordCheck = false);
    void cancelSync();
    void disconnect();

signals:
    void stateChanged();

private:
    static QString defaultWalletHome();
    QString defaultConfigPath() const;
    QString defaultStoragePath() const;

    void openOnStartup();
    bool beginOpen(const QString& config, const QString& storage,
                   const QString& password, bool onStartup, bool requirePasswordCheck = false);
    void applySnapshot(const WalletSnapshot& snapshot, bool newSession = false);
    void selectFeePayer(const QVector<WalletAccount>& accounts);
    void applySyncProgress(const WalletSyncProgress& progress);
    void refreshSnapshot();
    void pollSnapshot();
    void scheduleSnapshotPoll(bool retry);
    void checkReachability();

    WalletProvider& m_wallet;
    QString m_settingsApplication;
    const QString m_minimumFeeBalance;
    WalletUiState m_state;
    WalletAccountModel* m_accountModel;
    QNetworkAccessManager* m_network;
    QTimer* m_reachabilityTimer;
    QTimer* m_snapshotPollTimer;
    int m_snapshotRetryDelayMs = 1000;
    int m_refreshFailures = 0;
    bool m_refreshInFlight = false;
    bool m_started = false;
    QVector<WalletAccount> m_accounts;
    QStringList m_accountIdentities;
    quint64 m_operationGeneration = 0;
};
