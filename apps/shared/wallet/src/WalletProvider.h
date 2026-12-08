#pragma once

#include <QByteArray>
#include <QString>
#include <QStringList>
#include <QVector>

#include <functional>

enum class WalletFailure {
    None,
    WalletMissing,
    WalletUnavailable,
    OpenFailed,
    WrongPassword,
    CreateFailed,
    SaveFailed,
    ReadFailed,
    InvalidRequest,
    SubmissionFailed,
    CapabilityUnavailable,
};

QString walletFailureCode(WalletFailure failure);

struct WalletPaths {
    QString config;
    QString storage;
    // Sequencer-calibration statistics cache (v0.2.1 lez_core open/create_new take
    // this path). It need not exist — the wallet starts from empty stats and
    // recalibrates; it just lives alongside config/storage in the wallet home.
    QString statistics;
    QString password;
    bool requirePasswordCheck = false;
};

struct WalletAccountRead {
    QString accountId;
    QString status = QStringLiteral("read_failed");
    // Actor-wallet reads populate accountId, status and balanceHex.
    QString programOwner;
    QString balanceHex;
    QString nonceHex;
    QString dataHex;

    bool ok() const { return status == QStringLiteral("ok"); }
};

struct WalletAccount {
    QString address;
    QString balance;
    bool isPublic = true;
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

struct WalletTransaction {
    QString programId;
    QStringList accountIds;
    QVector<bool> signingRequirements;
    QVector<quint32> instruction;
    // Funded public wallet account paying the fee: a signer, or a separate
    // account that co-signs. Required; never a non-signing participant.
    QString feePayerId;
    // Actor-model transactions carry a root mention and a program for each account mention.
    quint64 rootMention = 0;
    QStringList actorProgramIds;
    QByteArray message;
};

struct WalletSubmission {
    WalletFailure failure = WalletFailure::None;
    QString nativeHash;

    bool accepted() const { return failure == WalletFailure::None && !nativeHash.isEmpty(); }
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
    virtual WalletSubmission submitPublicTransaction(
        const WalletTransaction& transaction) = 0;
    virtual void disconnect() = 0;
};
