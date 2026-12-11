#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QTemporaryDir>
#include <QtTest>

#include "LogosWalletProvider.h"
#include "logos_sdk.h"

namespace {
const QString account(64, QLatin1Char('a'));
const QString program(64, QLatin1Char('b'));
}

class LogosWalletActorTest : public QObject {
    Q_OBJECT
private slots:
    void opensAndCreatesWithPassword();
    void explicitUnlockDoesNotAdoptSharedSession();
    void readsNativeBalance_data();
    void readsNativeBalance();
    void readsDecimalNonces_data();
    void readsDecimalNonces();
    void submitsActorTransaction();
};

void LogosWalletActorTest::opensAndCreatesWithPassword()
{
    QTemporaryDir dir;
    const WalletPaths paths { dir.filePath("config"), dir.filePath("storage"), {}, "secret" };
    QFile storage(paths.storage);
    QVERIFY(storage.open(QIODevice::WriteOnly));
    storage.close();
    LogosModules modules;
    LogosWalletProvider provider(&modules);
    QVERIFY(provider.connect(paths).ok());
    QCOMPARE(modules.lez_core.openedPassword, QStringLiteral("secret"));
    QVERIFY(modules.lez_core.openedForceRpc);
    modules.lez_core.openResult = 25;
    QCOMPARE(provider.connect(paths).failure, WalletFailure::WrongPassword);
    modules.lez_core.openResult = 0;
    modules.lez_core.openedForceRpc = false;
    bool connected = false;
    provider.connectAsync(paths, [&connected](WalletSession session) { connected = session.ok(); });
    QTRY_VERIFY(connected);
    QVERIFY(modules.lez_core.openedForceRpc);
    provider.disconnect();
    QVERIFY(provider.createWallet(paths, "new-secret").ok());
    QCOMPARE(modules.lez_core.createdPassword, QStringLiteral("new-secret"));
    QVERIFY(modules.lez_core.createdForceRpc);
}

void LogosWalletActorTest::explicitUnlockDoesNotAdoptSharedSession()
{
    QTemporaryDir dir;
    const WalletPaths paths { dir.filePath("config"), dir.filePath("storage"), {}, {}, true };
    QFile storage(paths.storage);
    QVERIFY(storage.open(QIODevice::WriteOnly));
    storage.close();

    LogosModules modules;
    modules.lez_core.sequencerAddress = QStringLiteral("sequencer");
    modules.lez_core.openResult = 25;
    LogosWalletProvider provider(&modules);
    QVERIFY(provider.connect({}).adopted);
    QCOMPARE(modules.lez_core.openCalls, 0);
    provider.disconnect();

    QCOMPARE(provider.connect(paths).failure, WalletFailure::WrongPassword);
    QCOMPARE(modules.lez_core.openCalls, 1);
    WalletSession session;
    provider.connectAsync(paths, [&](WalletSession result) { session = std::move(result); });
    QTRY_COMPARE(session.failure, WalletFailure::WrongPassword);
    QVERIFY(!session.adopted);
    QCOMPARE(modules.lez_core.openCalls, 2);
}

void LogosWalletActorTest::readsNativeBalance_data()
{
    QTest::addColumn<QJsonArray>("actors");
    QTest::addColumn<QString>("expected");
    QTest::addColumn<bool>("readOk");
    const QJsonObject other { {"program", program}, {"data", "00ff"} };
    const auto native = [](const QString& data) {
        return QJsonObject { {"program", QString(64, QLatin1Char('0'))}, {"data", data} };
    };
    QTest::newRow("funded alongside another actor")
        << QJsonArray{other, native("01000000000000000100000000000000")}
        << QStringLiteral("18446744073709551617") << true;
    QTest::newRow("absent native actor") << QJsonArray{other} << QStringLiteral("0") << true;
    QTest::newRow("empty native state") << QJsonArray{native("")} << QStringLiteral("0") << true;
    QTest::newRow("short native state") << QJsonArray{native("ff")} << QStringLiteral("42") << false;
    QTest::newRow("noncanonical zero") << QJsonArray{native(QString(32, QLatin1Char('0')))}
                                       << QStringLiteral("42") << false;
    QTest::newRow("invalid actor id") << QJsonArray{QJsonObject{{"program", "invalid"}, {"data", "00"}}}
                                      << QStringLiteral("42") << false;
}

void LogosWalletActorTest::readsNativeBalance()
{
    QFETCH(QJsonArray, actors);
    QFETCH(QString, expected);
    QFETCH(bool, readOk);
    LogosModules modules;
    modules.lez_core.sequencerAddress = "sequencer";
    modules.lez_core.accounts = { QVariantMap { {"account_id", account}, {"is_public", true} } };
    const QJsonObject payload { {"nonce", "0"}, {"actor_states", actors} };
    modules.lez_core.publicAccounts[account] = QString::fromUtf8(QJsonDocument(payload).toJson());
    modules.lez_core.balances[account] = "42";
    LogosWalletProvider provider(&modules);
    const auto session = provider.connect({});
    QVERIFY(session.ok());
    QCOMPARE(session.snapshot.publicAccountReads.at(0).ok(), readOk);
    QCOMPARE(session.snapshot.accounts.at(0).balance, expected);
    QCOMPARE(modules.lez_core.balanceCalls, readOk ? 0 : 1);

    WalletSnapshot refreshed;
    provider.snapshotAsync(true, [&](WalletSnapshot snapshot) { refreshed = std::move(snapshot); });
    QTRY_COMPARE(refreshed.accounts.size(), 1);
    QVERIFY(refreshed.ok());
    QCOMPARE(refreshed.accounts.at(0).balance, expected);
    QCOMPARE(modules.lez_core.balanceCalls, readOk ? 0 : 2);
}

void LogosWalletActorTest::readsDecimalNonces_data()
{
    QTest::addColumn<QString>("nonce");
    QTest::addColumn<bool>("valid");
    QTest::newRow("max u128") << QStringLiteral("340282366920938463463374607431768211455") << true;
    QTest::newRow("overflow") << QStringLiteral("340282366920938463463374607431768211456") << false;
    QTest::newRow("hex") << QStringLiteral("ff") << false;
    QTest::newRow("empty") << QString() << false;
}

void LogosWalletActorTest::readsDecimalNonces()
{
    QFETCH(QString, nonce);
    QFETCH(bool, valid);
    LogosModules modules;
    modules.lez_core.sequencerAddress = "sequencer";
    modules.lez_core.publicAccounts[account] =
        QStringLiteral(R"({"nonce":"%1","actor_states":[]})").arg(nonce);
    LogosWalletProvider provider(&modules);
    QVERIFY(provider.connect({}).ok());
    QCOMPARE(provider.readPublicAccount(account).ok(), valid);
}

void LogosWalletActorTest::submitsActorTransaction()
{
    LogosModules modules;
    modules.lez_core.sequencerAddress = "sequencer";
    modules.lez_core.transactionResponse = QStringLiteral(
        R"({"success":true,"tx_hash":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"})");
    LogosWalletProvider provider(&modules);
    QVERIFY(provider.connect({}).ok());
    WalletTransaction tx;
    tx.programId = program;
    tx.accountIds = { account, account };
    tx.signingRequirements = { true, false };
    tx.feePayerId = account;
    tx.rootMention = 1;
    tx.actorProgramIds = { program, program };
    tx.message = QByteArray::fromHex("00ff");
    QVERIFY(provider.submitPublicTransaction(tx).accepted());
    QCOMPARE(modules.lez_core.submittedRootMention, quint64(1));
    QCOMPARE(modules.lez_core.submittedActorPrograms, tx.actorProgramIds);
    QCOMPARE(modules.lez_core.submittedInstruction, tx.message);
    tx.signingRequirements = { false, false };
    QVERIFY(provider.submitPublicTransaction(tx).accepted());
    QCOMPARE(modules.lez_core.submittedSigningRequirements, tx.signingRequirements);
    QCOMPARE(modules.lez_core.submittedPayerAccountId, account);
    tx.rootMention = 2;
    QCOMPARE(provider.submitPublicTransaction(tx).failure, WalletFailure::InvalidRequest);
}

QTEST_GUILESS_MAIN(LogosWalletActorTest)
#include "LogosWalletActorTest.moc"
