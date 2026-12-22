#pragma once

#include <QByteArray>
#include <QHash>
#include <QJsonValue>
#include <QString>
#include <QVector>

// One actor's state at a wallet address. A decode batch belongs to one program.
struct WalletActorRead {
    QString accountId;
    QString dataHex;

    bool operator==(const WalletActorRead& other) const
    {
        return accountId == other.accountId && dataHex == other.dataHex;
    }
};

struct WalletDecodedAccount {
    QString id;
    QString status;
    QString typeName;
    QJsonValue value;
    QHash<QString, QString> accountIds;
};

struct WalletDecodeResult {
    QString status;
    QString error;
    QVector<WalletDecodedAccount> accounts;

    bool ok() const { return status == QStringLiteral("ok"); }
};

class WalletIdlDecoder final {
public:
    static WalletDecodeResult decode(const QByteArray& idlJson,
                                     const QVector<WalletActorRead>& accounts);
};
