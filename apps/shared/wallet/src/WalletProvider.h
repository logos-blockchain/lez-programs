#pragma once

#include <QString>
#include <QVector>

#include <functional>

enum class WalletFailure {
    None,
    WalletMissing,
    WalletUnavailable,
    OpenFailed,
    // The storage is encrypted and no password, or a wrong one, was given.
    WrongPassword,
    CreateFailed,
    SaveFailed,
    ReadFailed,
    CapabilityUnavailable,
};

QString walletFailureCode(WalletFailure failure);

struct WalletPaths {
    QString config;
    QString storage;
    // Empty for an unencrypted storage.
    QString password;
    bool requirePasswordCheck = false;
};

struct WalletActorState {
    QString program;
    QString dataHex;
};

struct WalletAccountRead {
    QString accountId;
    QString status = QStringLiteral("read_failed");
    // The native balance, a little-endian u128.
    QString balanceHex;
    // Non-native actors with state, addressed by their deployed program.
    QVector<WalletActorState> actorStates;

    bool ok() const { return status == QStringLiteral("ok"); }
};

struct WalletAccount {
    QString address;
    QString balance;
    bool isPublic = true;
    QString readStatus;
    // Native-only accounts use the native program id. Multiple actors have no single owner.
    QString programOwner;
    QString displayAddress;
};

// The smallest fee reserve LEZ admits a wallet-built public transaction with:
// the wallet's 2,000,000 gas limit and one data byte at the minimum base fees
// (8). A balance below it can never pay; one above may still fall short when
// base fees rise or a transaction carries more data.
inline constexpr char MIN_FEE_RESERVE[] = "16000008";

// Compares u128 decimal strings without narrowing them.
bool balanceLess(QString left, QString right);

// A public account whose balance covers the fee-payer selection floor.
bool canPayFees(const WalletAccount& account, const QString& minimumBalance);

struct WalletSyncProgress {
    bool known = false;
    quint64 currentBlock = 0;
    quint64 targetBlock = 0;
    quint64 remainingBlocks = 0;
};

struct WalletSnapshot {
    WalletFailure failure = WalletFailure::None;
    QVector<WalletAccount> accounts;
    QVector<WalletAccountRead> publicAccountReads;
    quint64 lastSyncedBlock = 0;
    quint64 currentBlockHeight = 0;
    QString sequencerAddress;

    bool ok() const { return failure == WalletFailure::None; }
};

struct WalletSession {
    WalletFailure failure = WalletFailure::None;
    WalletSnapshot snapshot;
    bool adopted = false;

    bool ok() const { return failure == WalletFailure::None; }
};

struct WalletCreation {
    WalletFailure failure = WalletFailure::None;
    QString mnemonic;
    WalletSnapshot snapshot;

    bool ok() const { return failure == WalletFailure::None; }
};

struct WalletAccountCreation {
    WalletFailure failure = WalletFailure::None;
    QString accountId;
    WalletAccountRead publicAccount;
    WalletSnapshot snapshot;

    bool ok() const { return failure == WalletFailure::None; }
};

class WalletProvider {
public:
    using SessionCallback = std::function<void(WalletSession)>;
    using SnapshotCallback = std::function<void(WalletSnapshot)>;
    using HeightCallback = std::function<void(qint64)>;
    using ProgressCallback = std::function<void(WalletSyncProgress)>;

    virtual ~WalletProvider() = default;

    virtual WalletSession connect(const WalletPaths& paths) = 0;
    virtual void connectAsync(const WalletPaths& paths,
                              SessionCallback callback,
                              ProgressCallback progress = {}) = 0;
    virtual WalletCreation createWallet(const WalletPaths& paths,
                                        const QString& password) = 0;
    virtual WalletSnapshot snapshot(bool forceRefresh = false) = 0;
    virtual void snapshotAsync(bool forceRefresh,
                                SnapshotCallback callback,
                                ProgressCallback progress = {}) = 0;
    // The sequencer's current block height without syncing the wallet; -1 when unknown.
    virtual void currentBlockHeightAsync(HeightCallback callback) = 0;
    virtual void clearSnapshot() = 0;
    virtual WalletAccountCreation createAccount(bool isPublic) = 0;
    virtual WalletAccountRead readPublicAccount(const QString& accountId) const = 0;
    virtual void disconnect() = 0;
};
