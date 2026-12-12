#include "LogosWalletProvider.h"

#include <utility>

#include <algorithm>
#include <QByteArray>
#include <QDir>
#include <QEventLoop>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonParseError>
#include <QObject>
#include <QPointer>
#include <QThread>
#include <QTimer>
#include <QVariantList>
#include <QVariantMap>

#include "logos_sdk.h"

namespace {
constexpr int WALLET_FFI_SUCCESS = 0;
constexpr int CAPABILITY_WARMUP_RETRY_MS = 50;
constexpr int CAPABILITY_WARMUP_MAX_ATTEMPTS = 100;
// Wallet creation calibrates the configured sequencers before returning. The
// SDK's default remote-call timeout is 20 seconds, which is too short for a
// fresh wallet on a live network.
constexpr int WALLET_CREATE_TIMEOUT_MS = 120000;
constexpr quint64 SNAPSHOT_SYNC_CHUNK_BLOCKS = 512;

bool isHex(const QString& value, qsizetype size, bool lowercaseOnly = true)
{
    if (value.size() != size)
        return false;

    for (const QChar character : value) {
        const bool digit = character >= QLatin1Char('0')
            && character <= QLatin1Char('9');
        const bool lowercase = character >= QLatin1Char('a')
            && character <= QLatin1Char('f');
        const bool uppercase = character >= QLatin1Char('A')
            && character <= QLatin1Char('F');
        if (!digit && !lowercase && (!uppercase || lowercaseOnly))
            return false;
    }
    return true;
}

QString littleEndianU128ToDecimal(const QString& value)
{
    if (!isHex(value, 32))
        return {};

    QString decimal = QStringLiteral("0");
    for (int byteIndex = 15; byteIndex >= 0; --byteIndex) {
        bool parsed = false;
        int carry = value.mid(byteIndex * 2, 2).toInt(&parsed, 16);
        if (!parsed)
            return {};

        for (qsizetype digit = decimal.size(); digit-- > 0;) {
            const int next = (decimal.at(digit).unicode() - QLatin1Char('0').unicode())
                * 256 + carry;
            decimal[digit] = QLatin1Char(static_cast<char>('0' + next % 10));
            carry = next / 10;
        }
        while (carry > 0) {
            decimal.prepend(QLatin1Char(static_cast<char>('0' + carry % 10)));
            carry /= 10;
        }
    }

    return decimal;
}

WalletSession failedSession(WalletFailure failure)
{
    WalletSession session;
    session.failure = failure;
    session.snapshot.failure = failure;
    return session;
}

WalletCreation failedCreation(WalletFailure failure)
{
    // Keep the provider API synchronous for the existing QtRO contract, but
    // let the SDK perform the long-running calibration asynchronously.
    WalletCreation creation;
    creation.failure = failure;
    creation.snapshot.failure = failure;
    return creation;
}

void reportSyncProgress(const WalletProvider::ProgressCallback& progress,
                        quint64 currentBlock,
                        quint64 targetBlock)
{
    if (!progress)
        return;

    WalletSyncProgress update;
    update.known = targetBlock > 0;
    update.currentBlock = qMin(currentBlock, targetBlock);
    update.targetBlock = targetBlock;
    update.remainingBlocks = targetBlock > update.currentBlock
        ? targetBlock - update.currentBlock : 0;
    progress(update);
}

bool waitForCapability(LogosModules* logos)
{
    for (int attempt = 1; attempt <= CAPABILITY_WARMUP_MAX_ATTEMPTS; ++attempt) {
        if (!logos->lez_core.version().isEmpty())
            return true;
        if (attempt < CAPABILITY_WARMUP_MAX_ATTEMPTS)
            QThread::msleep(CAPABILITY_WARMUP_RETRY_MS);
    }
    return false;
}

WalletAccountRead parsePublicAccount(const QString& accountId,
                                     const QString& payload)
{
    WalletAccountRead read;
    read.accountId = accountId;
    if (!isHex(accountId, 64))
        return read;

    QJsonParseError parseError;
    const QJsonDocument document = QJsonDocument::fromJson(payload.toUtf8(), &parseError);
    if (parseError.error != QJsonParseError::NoError || !document.isObject())
        return read;

    const QJsonObject account = document.object();
    const QString owner = account.value(QStringLiteral("program_owner")).toString();
    const QString balance = account.value(QStringLiteral("balance")).toString();
    const QString nonce = account.value(QStringLiteral("nonce")).toString();
    const QString data = account.value(QStringLiteral("data")).toString();
    if (!isHex(owner, 64)
        || !isHex(balance, 32)
        || !isHex(nonce, 32)
        || data.size() % 2 != 0
        || !isHex(data, data.size())) {
        return read;
    }

    read.status = QStringLiteral("ok");
    read.programOwner = owner;
    read.balanceHex = balance;
    read.nonceHex = nonce;
    read.dataHex = data;
    return read;
}
void applyPublicRead(WalletAccount& account, const WalletAccountRead& read)
{
    account.readStatus = read.status;
    account.programOwner = read.programOwner;
    account.dataHex = read.dataHex;
}


}

struct LogosWalletProvider::Impl {
    explicit Impl(LogosAPI* api)
        : ownedLogos(std::make_unique<LogosModules>(api)), logos(ownedLogos.get())
    {
    }

    explicit Impl(LogosModules* value)
        : logos(value)
    {
    }

    // SDK replies can outlive this provider. Invalidate their guards before
    // saving or releasing the module caller during teardown.
    std::unique_ptr<QObject> callbackContext = std::make_unique<QObject>();
    std::unique_ptr<LogosModules> ownedLogos;
    LogosModules* logos = nullptr;
};

LogosWalletProvider::LogosWalletProvider(LogosAPI* api)
    : m_impl(std::make_unique<Impl>(api))
{
}

LogosWalletProvider::LogosWalletProvider(LogosModules* logos)
    : m_impl(std::make_unique<Impl>(logos))
{
}

LogosWalletProvider::~LogosWalletProvider()
{
    m_impl->callbackContext.reset();
    if (m_connected)
        save();
}

WalletSession LogosWalletProvider::connect(const WalletPaths& paths)
{
    clearSnapshot();
    if (!m_impl->logos)
        return failedSession(WalletFailure::WalletUnavailable);
    if (!waitForCapability(m_impl->logos))
        return failedSession(WalletFailure::CapabilityUnavailable);

    WalletSession session;
    if (sharedWalletIsOpen()) {
        session.adopted = true;
    } else {
        if (!QFileInfo::exists(paths.storage))
            return failedSession(WalletFailure::WalletMissing);
        if (m_impl->logos->lez_core.open(paths.config, paths.storage, paths.statistics)
            != WALLET_FFI_SUCCESS) {
            return failedSession(WalletFailure::OpenFailed);
        }
    }

    m_connected = true;
    session.snapshot = snapshot(true);
    session.failure = session.snapshot.failure;
    return session;
}

void LogosWalletProvider::connectAsync(const WalletPaths& paths,
                                       SessionCallback callback,
                                       ProgressCallback progress)
{
    clearSnapshot();
    ++m_generation;
    const quint64 generation = m_generation;
    const auto sharedCallback = std::make_shared<SessionCallback>(std::move(callback));
    if (!m_impl->logos) {
        QTimer::singleShot(0, m_impl->callbackContext.get(), [sharedCallback]() {
            (*sharedCallback)(failedSession(WalletFailure::WalletUnavailable));
        });
        return;
    }

    const auto sharedProgress = std::make_shared<ProgressCallback>(std::move(progress));
    retryCapabilityAsync(paths, 1, generation, sharedCallback, sharedProgress);
}

void LogosWalletProvider::retryCapabilityAsync(
    const WalletPaths& paths,
    int attempt,
    quint64 generation,
    const std::shared_ptr<SessionCallback>& callback,
    const std::shared_ptr<ProgressCallback>& progress)
{
    if (generation != m_generation)
        return;

    const QPointer<QObject> alive(m_impl->callbackContext.get());
    m_impl->logos->lez_core.versionAsync(
        [this, alive, paths, attempt, generation, callback, progress](QString version) {
            if (!alive || generation != m_generation)
                return;
            if (version.isEmpty()) {
                if (attempt >= CAPABILITY_WARMUP_MAX_ATTEMPTS) {
                    (*callback)(failedSession(WalletFailure::CapabilityUnavailable));
                    return;
                }
                QTimer::singleShot(CAPABILITY_WARMUP_RETRY_MS,
                                   m_impl->callbackContext.get(),
                                   [this, paths, attempt, generation, callback, progress]() {
                    retryCapabilityAsync(paths, attempt + 1, generation, callback, progress);
                });
                return;
            }

            openAfterCapabilityAsync(paths, generation, callback, progress);
        });
}

void LogosWalletProvider::openAfterCapabilityAsync(
    const WalletPaths& paths,
    quint64 generation,
    const std::shared_ptr<SessionCallback>& callback,
    const std::shared_ptr<ProgressCallback>& progress)
{
    if (generation != m_generation)
        return;

    const QPointer<QObject> alive(m_impl->callbackContext.get());
    const auto finishOpen = std::make_shared<std::function<void(bool, WalletFailure)>>();
    *finishOpen = [this, alive, generation, callback, progress](bool adopted,
                                                         WalletFailure failure) {
        if (!alive || generation != m_generation)
            return;
        if (failure != WalletFailure::None) {
            (*callback)(failedSession(failure));
            return;
        }

        m_connected = true;
        loadSnapshotAsync(generation,
            [this, alive, generation, adopted, callback](WalletSnapshot snapshot) {
                if (!alive || generation != m_generation)
                    return;
                WalletSession session;
                session.adopted = adopted;
                session.failure = snapshot.failure;
                session.snapshot = std::move(snapshot);
                (*callback)(std::move(session));
            }, *progress);
    };

    const auto openStored = [this, alive, generation, paths, finishOpen]() {
        if (!alive || generation != m_generation)
            return;
        if (!QFileInfo::exists(paths.storage)) {
            (*finishOpen)(false, WalletFailure::WalletMissing);
            return;
        }
        m_impl->logos->lez_core.openAsync(
            paths.config, paths.storage, paths.statistics,
            [this, alive, generation, finishOpen](int result) {
                if (!alive || generation != m_generation)
                    return;
                (*finishOpen)(false, result == WALLET_FFI_SUCCESS
                    ? WalletFailure::None : WalletFailure::OpenFailed);
            });
    };

    m_impl->logos->lez_core.get_sequencer_addrAsync(
        [this, alive, generation, finishOpen, openStored](QString address) {
            if (!alive || generation != m_generation)
                return;
            if (!address.isEmpty()) {
                (*finishOpen)(true, WalletFailure::None);
                return;
            }
            m_impl->logos->lez_core.list_accountsAsync(
                [this, alive, generation, finishOpen, openStored](QVariantList accounts) {
                    if (!alive || generation != m_generation)
                        return;
                    if (!accounts.isEmpty())
                        (*finishOpen)(true, WalletFailure::None);
                    else
                        openStored();
                });
        });
}

WalletCreation LogosWalletProvider::createWallet(const WalletPaths& paths,
                                                  const QString& password)
{
    clearSnapshot();
    if (!m_impl->logos)
        return failedCreation(WalletFailure::WalletUnavailable);

    const QFileInfo configInfo(paths.config);
    const QFileInfo storageInfo(paths.storage);
    if (!QDir().mkpath(configInfo.absolutePath())
        || !QDir().mkpath(storageInfo.absolutePath())) {
        return failedCreation(WalletFailure::CreateFailed);
    }

    struct CreationState {
        QString mnemonic;
        bool finished = false;
    };
    const auto state = std::make_shared<CreationState>();
    const QPointer<QObject> alive(m_impl->callbackContext.get());
    QEventLoop waitForCreation;
    QObject::connect(m_impl->callbackContext.get(), &QObject::destroyed,
                     &waitForCreation, &QEventLoop::quit);
    m_impl->logos->lez_core.create_newAsync(
        paths.config, paths.storage, paths.statistics, password,
        [state, waiting = QPointer<QEventLoop>(&waitForCreation)](QString mnemonic) {
            state->mnemonic = std::move(mnemonic);
            state->finished = true;
            if (waiting)
                waiting->quit();
        }, Timeout(WALLET_CREATE_TIMEOUT_MS));
    if (alive && !state->finished)
        waitForCreation.exec();
    if (!alive)
        return failedCreation(WalletFailure::WalletUnavailable);

    WalletCreation creation;
    creation.mnemonic = std::move(state->mnemonic);
    if (creation.mnemonic.isEmpty())
        return failedCreation(WalletFailure::CreateFailed);

    m_connected = true;
    if (!save()) {
        creation.failure = WalletFailure::SaveFailed;
        creation.snapshot.failure = creation.failure;
        return creation;
    }

    return creation;
}

WalletSnapshot LogosWalletProvider::snapshot(bool forceRefresh)
{
    if (m_snapshotReady && !forceRefresh)
        return m_snapshot;
    if (!m_connected) {
        WalletSnapshot result;
        result.failure = WalletFailure::WalletUnavailable;
        return result;
    }

    WalletSnapshot result = loadSnapshot();
    if (result.ok()) {
        m_snapshot = result;
        m_snapshotReady = true;
    }
    return result;
}

void LogosWalletProvider::snapshotAsync(bool forceRefresh,
                                        SnapshotCallback callback,
                                        ProgressCallback progress)
{
    if (m_snapshotReady && !forceRefresh) {
        const WalletSnapshot snapshot = m_snapshot;
        QTimer::singleShot(0, m_impl->callbackContext.get(),
                           [callback = std::move(callback), snapshot]() mutable {
            callback(snapshot);
        });
        return;
    }
    if (!m_connected) {
        WalletSnapshot snapshot;
        snapshot.failure = WalletFailure::WalletUnavailable;
        QTimer::singleShot(0, m_impl->callbackContext.get(),
                           [callback = std::move(callback), snapshot]() mutable {
            callback(snapshot);
        });
        return;
    }
    loadSnapshotAsync(++m_generation, std::move(callback), std::move(progress));
}

void LogosWalletProvider::currentBlockHeightAsync(HeightCallback callback)
{
    if (!m_impl->logos || !m_connected) {
        QTimer::singleShot(0, m_impl->callbackContext.get(),
                           [callback = std::move(callback)]() { callback(-1); });
        return;
    }

    const QPointer<QObject> alive(m_impl->callbackContext.get());
    m_impl->logos->lez_core.get_current_block_heightAsync(
        [alive, callback = std::move(callback)](int height) {
            if (alive)
                callback(height > 0 ? height : -1);
        });
}

void LogosWalletProvider::clearSnapshot()
{
    m_snapshot = {};
    m_snapshotReady = false;
}

WalletAccountCreation LogosWalletProvider::createAccount(bool isPublic)
{
    WalletAccountCreation creation;
    if (!m_connected || !m_impl->logos) {
        creation.failure = WalletFailure::WalletUnavailable;
        return creation;
    }

    creation.accountId = isPublic
        ? m_impl->logos->lez_core.create_account_public()
        : m_impl->logos->lez_core.create_account_private();
    if (!isHex(creation.accountId, 64)) {
        creation.failure = WalletFailure::CreateFailed;
        return creation;
    }
    if (!save()) {
        creation.failure = WalletFailure::SaveFailed;
        return creation;
    }

    ++m_generation;
    if (isPublic)
        creation.publicAccount = readPublicAccount(creation.accountId);

    if (m_snapshotReady) {
        WalletAccount account;
        account.address = creation.accountId;
        account.displayAddress =
            m_impl->logos->lez_core.account_id_to_base58(creation.accountId);
        account.isPublic = isPublic;
        if (isPublic) {
            applyPublicRead(account, creation.publicAccount);
            auto read = std::find_if(
                m_snapshot.publicAccountReads.begin(),
                m_snapshot.publicAccountReads.end(),
                [&creation](const WalletAccountRead& existing) {
                    return existing.accountId == creation.accountId;
                });
            if (read == m_snapshot.publicAccountReads.end())
                m_snapshot.publicAccountReads.append(creation.publicAccount);
            else
                *read = creation.publicAccount;
        } else {
            account.readStatus = QStringLiteral("private");
        }
        if (isPublic && creation.publicAccount.ok())
            account.balance = littleEndianU128ToDecimal(creation.publicAccount.balanceHex);
        else
            account.balance = m_impl->logos->lez_core.get_balance(
                creation.accountId, isPublic);
        auto existing = std::find_if(
            m_snapshot.accounts.begin(), m_snapshot.accounts.end(),
            [&creation](const WalletAccount& candidate) {
                return candidate.address == creation.accountId;
            });
        if (existing == m_snapshot.accounts.end())
            m_snapshot.accounts.append(account);
        else
            *existing = account;
        creation.snapshot = m_snapshot;
    }
    return creation;
}

WalletAccountRead LogosWalletProvider::readPublicAccount(const QString& accountId) const
{
    if (!m_impl->logos || !isHex(accountId, 64))
        return WalletAccountRead { accountId };
    return parsePublicAccount(
        accountId,
        m_impl->logos->lez_core.get_account_public(accountId));
}

WalletSubmission LogosWalletProvider::submitPublicTransaction(
    const WalletTransaction& transaction)
{
    WalletSubmission submission;
    if (!m_connected || !m_impl->logos) {
        submission.failure = WalletFailure::WalletUnavailable;
        return submission;
    }
    if (!isHex(transaction.programId, 64)
        || transaction.accountIds.size() != transaction.signingRequirements.size()) {
        submission.failure = WalletFailure::InvalidRequest;
        return submission;
    }
    for (const QString& accountId : transaction.accountIds) {
        if (!isHex(accountId, 64)) {
            submission.failure = WalletFailure::InvalidRequest;
            return submission;
        }
    }
    if (!isHex(transaction.feePayerId, 64)) {
        submission.failure = WalletFailure::InvalidRequest;
        return submission;
    }
    for (qsizetype i = 0; i < transaction.accountIds.size(); ++i) {
        if (transaction.accountIds.at(i) == transaction.feePayerId
            && !transaction.signingRequirements.at(i)) {
            submission.failure = WalletFailure::InvalidRequest;
            return submission;
        }
    }

    // `send_generic_public_transaction`'s `instruction` param is a byte string
    // (bstr). Passing a QVariantList<u32> makes the module's QtRO glue mangle it,
    // so the guest reads a garbage Instruction variant. Send the little-endian
    // bytes of the u32 words instead — same encoding the AMM swap path uses.
    // See docs/amm-swap-qtro-serialization-bug.md.
    QByteArray instructionBytes;
    instructionBytes.reserve(
        static_cast<int>(transaction.instruction.size() * sizeof(quint32)));
    for (const quint32 word : transaction.instruction) {
        instructionBytes.append(static_cast<char>(word & 0xff));
        instructionBytes.append(static_cast<char>((word >> 8) & 0xff));
        instructionBytes.append(static_cast<char>((word >> 16) & 0xff));
        instructionBytes.append(static_cast<char>((word >> 24) & 0xff));
    }

    const QString response =
        m_impl->logos->lez_core.send_generic_public_transaction(
            transaction.accountIds,
            transaction.signingRequirements,
            instructionBytes,
            transaction.programId,
            transaction.feePayerId);

    QJsonParseError parseError;
    const QJsonDocument document = QJsonDocument::fromJson(response.toUtf8(), &parseError);
    if (parseError.error != QJsonParseError::NoError || !document.isObject()) {
        submission.failure = WalletFailure::SubmissionFailed;
        return submission;
    }

    const QJsonObject result = document.object();
    const QJsonValue success = result.value(QStringLiteral("success"));
    const QJsonValue error = result.value(QStringLiteral("error"));
    const QString hash = result.value(QStringLiteral("tx_hash")).toString();
    const bool emptyError = error.isUndefined()
        || error.isNull()
        || (error.isString() && error.toString().isEmpty());
    if (!success.isBool()
        || !success.toBool()
        || !emptyError
        || !isHex(hash, 64, false)) {
        submission.failure = WalletFailure::SubmissionFailed;
        return submission;
    }

    submission.nativeHash = hash.toLower();
    return submission;
}

void LogosWalletProvider::disconnect()
{
    ++m_generation;
    if (m_connected)
        save();
    clearSnapshot();
    m_connected = false;
}

bool LogosWalletProvider::sharedWalletIsOpen() const
{
    if (!m_impl->logos)
        return false;
    if (!m_impl->logos->lez_core.get_sequencer_addr().isEmpty())
        return true;
    return !m_impl->logos->lez_core.list_accounts().isEmpty();
}

WalletSnapshot LogosWalletProvider::loadSnapshot()
{
    WalletSnapshot result;
    result.currentBlockHeight = static_cast<quint64>(
        qMax(0, m_impl->logos->lez_core.get_current_block_height()));
    const auto previousBlock = static_cast<quint64>(qMax(0, m_impl->logos->lez_core.get_last_synced_block()));
    if (result.currentBlockHeight > previousBlock) {
        // A sync can advance the in-memory height before a disk write fails.
        m_savePending = true;
        if (m_impl->logos->lez_core.sync_to_block(result.currentBlockHeight) != WALLET_FFI_SUCCESS) {
            result.failure = WalletFailure::ReadFailed;
            return result;
        }
    }
    result.lastSyncedBlock = static_cast<quint64>(
        qMax(0, m_impl->logos->lez_core.get_last_synced_block()));
    result.sequencerAddress = m_impl->logos->lez_core.get_sequencer_addr();

    const QVariantList entries = m_impl->logos->lez_core.list_accounts();
    result.accounts.reserve(entries.size());
    result.publicAccountReads.reserve(entries.size());
    for (const QVariant& value : entries) {
        const QVariantMap entry = value.toMap();
        const QString address = entry.value(QStringLiteral("account_id")).toString();
        if (entry.isEmpty() || !isHex(address, 64)) {
            result.failure = WalletFailure::ReadFailed;
            return result;
        }

        WalletAccount account;
        account.address = address;
        account.displayAddress = m_impl->logos->lez_core.account_id_to_base58(address);
        account.isPublic = entry.value(QStringLiteral("is_public"), true).toBool();
        if (account.isPublic) {
            const WalletAccountRead read = readPublicAccount(address);
            result.publicAccountReads.append(read);
            applyPublicRead(account, read);
            account.balance = read.ok()
                ? littleEndianU128ToDecimal(read.balanceHex)
                : m_impl->logos->lez_core.get_balance(address, true);
        } else {
            account.readStatus = QStringLiteral("private");
            account.balance = m_impl->logos->lez_core.get_balance(address, false);
        }
        result.accounts.append(account);
    }

    if (m_savePending && !save())
        result.failure = WalletFailure::SaveFailed;
    return result;
}

void LogosWalletProvider::loadSnapshotAsync(quint64 generation,
                                            SnapshotCallback callback,
                                            ProgressCallback progress)
{
    if (!m_impl->logos || generation != m_generation)
        return;

    const QPointer<QObject> alive(m_impl->callbackContext.get());
    const auto completed = std::make_shared<SnapshotCallback>(std::move(callback));
    const auto progressCallback = std::make_shared<ProgressCallback>(std::move(progress));
    const auto failed = std::make_shared<std::function<void(WalletFailure)>>();
    *failed = [this, alive, generation, completed](WalletFailure failure) {
        if (!alive || generation != m_generation)
            return;
        WalletSnapshot snapshot;
        snapshot.failure = failure;
        (*completed)(std::move(snapshot));
    };

    const auto loadAccounts = std::make_shared<std::function<void(int)>>();
    *loadAccounts = [this, alive, generation, completed, failed](int currentHeight) {
        if (!alive || generation != m_generation)
            return;

        m_impl->logos->lez_core.get_last_synced_blockAsync(
            [this, alive, generation, currentHeight, completed, failed](int lastSynced) {
                if (!alive || generation != m_generation)
                    return;
                m_impl->logos->lez_core.get_sequencer_addrAsync(
                    [this, alive, generation, currentHeight, lastSynced, completed, failed](
                        QString address) {
                        if (!alive || generation != m_generation)
                            return;
                        m_impl->logos->lez_core.list_accountsAsync(
                            [this, alive, generation, currentHeight, lastSynced,
                             address = std::move(address), completed, failed](
                                QVariantList entries) {
                                if (!alive || generation != m_generation)
                                    return;

                                struct SnapshotState {
                                    WalletSnapshot snapshot;
                                    QVector<WalletAccountRead> publicReads;
                                    QVector<bool> publicFlags;
                                    qsizetype remaining = 0;
                                };
                                auto state = std::make_shared<SnapshotState>();
                                state->snapshot.currentBlockHeight = static_cast<quint64>(
                                    qMax(0, currentHeight));
                                state->snapshot.lastSyncedBlock = static_cast<quint64>(
                                    qMax(0, lastSynced));
                                state->snapshot.sequencerAddress = std::move(address);
                                state->snapshot.accounts.resize(entries.size());
                                state->publicReads.resize(entries.size());
                                state->publicFlags.resize(entries.size());
                                state->remaining = entries.size();

                                for (qsizetype index = 0; index < entries.size(); ++index) {
                                    const QVariantMap entry = entries.at(index).toMap();
                                    const QString accountId = entry
                                        .value(QStringLiteral("account_id")).toString();
                                    if (entry.isEmpty() || !isHex(accountId, 64)) {
                                        (*failed)(WalletFailure::ReadFailed);
                                        return;
                                    }
                                    state->snapshot.accounts[index] = WalletAccount {
                                        accountId,
                                        {},
                                        entry.value(QStringLiteral("is_public"), true).toBool(),
                                    };
                                    state->snapshot.accounts[index].displayAddress =
                                        m_impl->logos->lez_core.account_id_to_base58(accountId);
                                    state->publicFlags[index] =
                                        state->snapshot.accounts.at(index).isPublic;
                                }

                                auto finishOne = std::make_shared<std::function<void()>>();
                                *finishOne = [this, alive, generation, state, completed]() mutable {
                                    if (!alive || generation != m_generation || --state->remaining > 0)
                                        return;
                                    for (qsizetype index = 0;
                                         index < state->publicReads.size(); ++index) {
                                        if (state->publicFlags.at(index))
                                            state->snapshot.publicAccountReads.append(
                                                state->publicReads.at(index));
                                    }
                                    auto finish = [this, alive, generation, state, completed](int result) mutable {
                                        if (!alive || generation != m_generation)
                                            return;
                                        m_savePending = result != WALLET_FFI_SUCCESS;
                                        if (m_savePending)
                                            state->snapshot.failure = WalletFailure::SaveFailed;
                                        if (state->snapshot.ok()) {
                                            m_snapshot = state->snapshot;
                                            m_snapshotReady = true;
                                        }
                                        (*completed)(std::move(state->snapshot));
                                    };
                                    if (m_savePending)
                                        m_impl->logos->lez_core.saveAsync(std::move(finish));
                                    else
                                        finish(WALLET_FFI_SUCCESS);
                                };

                                if (entries.isEmpty()) {
                                    state->remaining = 1;
                                    (*finishOne)();
                                    return;
                                }

                                for (qsizetype index = 0; index < entries.size(); ++index) {
                                    const WalletAccount account = state->snapshot.accounts.at(index);
                                    if (!account.isPublic) {
                                        state->snapshot.accounts[index].readStatus = QStringLiteral("private");
                                        m_impl->logos->lez_core.get_balanceAsync(
                                            account.address, false,
                                            [state, finishOne, index](QString balance) {
                                                state->snapshot.accounts[index].balance =
                                                    std::move(balance);
                                                (*finishOne)();
                                            });
                                        continue;
                                    }

                                    m_impl->logos->lez_core.get_account_publicAsync(
                                        account.address,
                                        [this, alive, generation, state, finishOne, index,
                                         accountId = account.address](QString payload) {
                                            if (!alive || generation != m_generation)
                                                return;
                                            const WalletAccountRead read =
                                                parsePublicAccount(accountId, payload);
                                            state->publicReads[index] = read;
                                            applyPublicRead(state->snapshot.accounts[index], read);
                                            if (read.ok()) {
                                                state->snapshot.accounts[index].balance =
                                                    littleEndianU128ToDecimal(read.balanceHex);
                                                (*finishOne)();
                                                return;
                                            }
                                            m_impl->logos->lez_core.get_balanceAsync(
                                                accountId, true,
                                                [state, finishOne, index](QString balance) {
                                                    state->snapshot.accounts[index].balance =
                                                        std::move(balance);
                                                    (*finishOne)();
                                                });
                                        });
                                }
                            });
                    });
            });
    };

    m_impl->logos->lez_core.get_current_block_heightAsync(
        [this, alive, generation, failed, loadAccounts, progressCallback](
            int currentHeight) {
            if (!alive || generation != m_generation)
                return;

            m_impl->logos->lez_core.get_last_synced_blockAsync(
                [this, alive, generation, currentHeight, failed, loadAccounts, progressCallback](
                    int lastSynced) {
                    if (!alive || generation != m_generation)
                        return;

                    const quint64 target = static_cast<quint64>(qMax(0, currentHeight));
                    const quint64 starting = qMin(
                        target, static_cast<quint64>(qMax(0, lastSynced)));
                    if (target <= starting) {
                        reportSyncProgress(*progressCallback, target, target);
                        (*loadAccounts)(currentHeight);
                        return;
                    }

                    reportSyncProgress(*progressCallback, starting, target);
                    const auto syncNext = std::make_shared<std::function<void(quint64)>>();
                    const std::weak_ptr<std::function<void(quint64)>> weakSyncNext = syncNext;
                    *syncNext = [this, alive, generation, currentHeight, target, failed,
                                 loadAccounts, progressCallback, weakSyncNext](quint64 current) {
                        if (!alive || generation != m_generation)
                            return;
                        if (current >= target) {
                            (*loadAccounts)(currentHeight);
                            return;
                        }

                        const quint64 next = qMin(target, current + SNAPSHOT_SYNC_CHUNK_BLOCKS);
                        m_savePending = true;
                        // Keep recursion alive only while the SDK owns a pending callback.
                        m_impl->logos->lez_core.sync_to_blockAsync(
                            static_cast<int>(next),
                            [this, alive, generation, target, next, failed,
                             progressCallback, syncNext = weakSyncNext.lock()](int result) {
                                if (!alive || generation != m_generation)
                                    return;
                                if (result != WALLET_FFI_SUCCESS) {
                                    (*failed)(WalletFailure::ReadFailed);
                                    return;
                                }
                                reportSyncProgress(*progressCallback, next, target);
                                (*syncNext)(next);
                            });
                    };
                    (*syncNext)(starting);
                });
        });
}

bool LogosWalletProvider::save()
{
    m_savePending = !m_impl->logos
        || m_impl->logos->lez_core.save() != WALLET_FFI_SUCCESS;
    return !m_savePending;
}
