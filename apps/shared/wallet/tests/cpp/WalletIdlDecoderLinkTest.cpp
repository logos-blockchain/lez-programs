#include "WalletIdlDecoder.h"

#include <QFile>
#include <QJsonObject>
#include <QtTest>

class WalletIdlDecoderLinkTest final : public QObject {
    Q_OBJECT

private slots:
    void rejectsInvalidIdl();
    void decodesTokenActors();
};

void WalletIdlDecoderLinkTest::rejectsInvalidIdl()
{
    const WalletDecodeResult result = WalletIdlDecoder::decode(
        QByteArrayLiteral("not-json"), {});

    QCOMPARE(result.status, QStringLiteral("error"));
    QCOMPARE(result.error, QStringLiteral("invalid_idl"));
}

void WalletIdlDecoderLinkTest::decodesTokenActors()
{
    QFile idl(QStringLiteral(TOKEN_IDL_PATH));
    QVERIFY(idl.open(QIODevice::ReadOnly));

    const QString definition(64, QLatin1Char('a'));
    const QString holding(64, QLatin1Char('b'));
    const QString amount(32, QLatin1Char('f'));
    const WalletDecodeResult result = WalletIdlDecoder::decode(idl.readAll(), {
        { definition, QStringLiteral("000400000054455354") + amount + QStringLiteral("00") },
        { holding, QStringLiteral("01") + definition + amount },
    });

    QVERIFY2(result.ok(), qPrintable(result.error));
    QCOMPARE(result.accounts.size(), 2);
    const auto& token = result.accounts.first();
    QCOMPARE(token.id, definition);
    QCOMPARE(token.status, QStringLiteral("decoded"));
    QCOMPARE(token.typeName, QStringLiteral("TokenDefinition"));
    QCOMPARE(token.value.toObject().value(QStringLiteral("name")).toString(), QStringLiteral("TEST"));

    const auto& balance = result.accounts.last();
    QCOMPARE(balance.id, holding);
    QCOMPARE(balance.status, QStringLiteral("decoded"));
    QCOMPARE(balance.typeName, QStringLiteral("TokenHolding"));
    const QJsonObject fields = balance.value.toObject();
    QCOMPARE(balance.accountIds.value(fields.value(QStringLiteral("definition_id")).toString()),
             definition);
    QCOMPARE(fields.value(QStringLiteral("balance")).toString(),
             QStringLiteral("340282366920938463463374607431768211455"));
}

QTEST_GUILESS_MAIN(WalletIdlDecoderLinkTest)
#include "WalletIdlDecoderLinkTest.moc"
