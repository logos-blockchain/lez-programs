#pragma once

#include <memory>

#include <QObject>

#include "WalletProvider.h"

class LogosAPI;
struct LogosModules;

class LogosWalletProvider final : public QObject, public WalletProvider {
public:
    explicit LogosWalletProvider(LogosAPI* api);
    explicit LogosWalletProvider(LogosModules* logos);
    ~LogosWalletProvider() override;

    WalletSession connect(const WalletPaths& paths) override;
    void connectAsync(const WalletPaths& paths,
                      SessionCallback callback,
                      ProgressCallback progress = {}) override;
    WalletCreation createWallet(const WalletPaths& paths,
                                const QString& password) override;
    WalletSnapshot snapshot(bool forceRefresh = false) override;
    void snapshotAsync(bool forceRefresh,
                       SnapshotCallback callback,
                       ProgressCallback progress = {}) override;
    void currentBlockHeightAsync(HeightCallback callback) override;
    void clearSnapshot() override;
    WalletAccountCreation createAccount(bool isPublic) override;
    WalletAccountRead readPublicAccount(const QString& accountId) const override;
    WalletSubmission submitPublicTransaction(
        const WalletTransaction& transaction) override;
    void disconnect() override;

private:
    bool sharedWalletIsOpen() const;
    WalletSnapshot loadSnapshot();
    void loadSnapshotAsync(quint64 generation,
                           SnapshotCallback callback,
                           ProgressCallback progress = {});
    void retryCapabilityAsync(const WalletPaths& paths,
                              int attempt,
                              quint64 generation,
                              const std::shared_ptr<SessionCallback>& callback,
                              const std::shared_ptr<ProgressCallback>& progress);
    void openAfterCapabilityAsync(const WalletPaths& paths,
                                  quint64 generation,
                                  const std::shared_ptr<SessionCallback>& callback,
                                  const std::shared_ptr<ProgressCallback>& progress);
    bool save();

    struct Impl;
    std::unique_ptr<Impl> m_impl;
    WalletSnapshot m_snapshot;
    bool m_snapshotReady = false;
    bool m_savePending = false;
    bool m_connected = false;
    quint64 m_generation = 0;
};
