#include "WalletPortfolioService.h"

#include <QtTest>

#include <algorithm>
#include <utility>

// The service normally links this symbol from wallet-idl-decoder. Every test
// injects a decoder, so keep this target independent from the Rust FFI library.
WalletDecodeResult WalletIdlDecoder::decode(const QByteArray&,
                                            const QVector<WalletActorRead>&)
{
    return {
        QStringLiteral("error"),
        QStringLiteral("unexpected_default_decoder"),
        {},
    };
}

namespace {
const QString DEFINITION_ID(64, QLatin1Char('a'));
const QString DEFINITION_BASE58 = QStringLiteral("base58-definition");
const QString HOLDING_ID(64, QLatin1Char('b'));
const QString TOKEN_PROGRAM_ID(64, QLatin1Char('c'));
const QString AMM_ACCOUNT_ID(64, QLatin1Char('d'));
const QString AMM_PROGRAM_ID(64, QLatin1Char('e'));

WalletAccountRead read(const QString& accountId,
                       const QString& programOwner,
                       const QString& data)
{
    WalletAccountRead result;
    result.accountId = accountId;
    result.status = QStringLiteral("ok");
    result.balanceHex = QString(32, QLatin1Char('0'));
    result.actorStates = { { programOwner, data } };
    return result;
}

WalletPortfolioRequest request(const QString& name = QStringLiteral("Test token"))
{
    WalletSnapshot snapshot;
    snapshot.publicAccountReads = {
        read(DEFINITION_ID, TOKEN_PROGRAM_ID, QStringLiteral("definition")),
        read(HOLDING_ID, TOKEN_PROGRAM_ID, QStringLiteral("holding")),
        read(AMM_ACCOUNT_ID, AMM_PROGRAM_ID, QStringLiteral("amm")),
    };
    WalletPortfolioRequest result(snapshot);
    result.tokenDefinitionIds = { DEFINITION_BASE58 };
    result.tokens = { QVariantMap {
        { QStringLiteral("definitionId"), DEFINITION_BASE58 },
        { QStringLiteral("definitionIdHex"), DEFINITION_ID },
        { QStringLiteral("name"), name },
    } };
    result.tokenProgramId = TOKEN_PROGRAM_ID;
    result.tokenIdl = QByteArrayLiteral("token-idl");
    return result;
}

WalletDecodedAccount tokenDefinition()
{
    WalletDecodedAccount account;
    account.id = DEFINITION_ID;
    account.status = QStringLiteral("decoded");
    account.typeName = QStringLiteral("TokenDefinition");
    account.value = QJsonObject {
        { QStringLiteral("name"), QStringLiteral("Test token") },
    };
    return account;
}

WalletDecodedAccount tokenHolding()
{
    WalletDecodedAccount account;
    account.id = HOLDING_ID;
    account.status = QStringLiteral("decoded");
    account.typeName = QStringLiteral("TokenHolding");
    account.value = QJsonObject {
        { QStringLiteral("definition_id"), QStringLiteral("definition") },
        { QStringLiteral("balance"), QStringLiteral("25") },
    };
    account.accountIds.insert(QStringLiteral("definition"), DEFINITION_ID);
    return account;
}

WalletDecodedAccount ammAccount()
{
    WalletDecodedAccount account;
    account.id = AMM_ACCOUNT_ID;
    account.status = QStringLiteral("decoded");
    account.typeName = QStringLiteral("PoolDefinition");
    account.value = QJsonObject {
        { QStringLiteral("reserve_a"), QStringLiteral("70") },
    };
    return account;
}

WalletPortfolioService::Decoder decoder(int* calls, WalletDecodedAccount extraAccount = {})
{
    return [calls, extraAccount = std::move(extraAccount)](
               const QByteArray& idl, const QVector<WalletActorRead>& reads) {
        ++*calls;
        WalletDecodeResult result;
        result.status = QStringLiteral("ok");
        for (const WalletActorRead& item : reads) {
            if (item.accountId == extraAccount.id)
                result.accounts.append(extraAccount);
            else if (idl == QByteArrayLiteral("amm-idl")) {
                WalletDecodedAccount amm = ammAccount();
                amm.id = item.accountId;
                result.accounts.append(amm);
            } else if (item.accountId == DEFINITION_ID)
                result.accounts.append(tokenDefinition());
            else if (item.accountId == HOLDING_ID)
                result.accounts.append(tokenHolding());
        }
        return result;
    };
}
}

class WalletPortfolioServiceTest : public QObject {
    Q_OBJECT

private slots:
    void acceptsBase58DefinitionsAndReusesUnchangedDecodes();
    void combinesActorPresentationsWithoutHidingTheAddress();
    void distinguishesNativeBalanceFromTokenStateInTheCache();
    void sumsHoldingsWithoutFloatingPointLoss();
    void retriesAfterDecoderFailure();
    void rejectsMalformedHolding();
    void exposesPerAccountDecodeFailure_data();
    void exposesPerAccountDecodeFailure();
    void keepsUnlistedHoldingVisibleWithoutAddingAnAsset();
    void presentsActorsWithoutARegistry();
    void exposesUnreadPublicAccountWithoutZeroBalance();
    void exposesUnresolvedDefinitions();
};

void WalletPortfolioServiceTest::acceptsBase58DefinitionsAndReusesUnchangedDecodes()
{
    int decodeCalls = 0;
    WalletPortfolioService service(decoder(&decodeCalls));
    service.registerProgram(AMM_PROGRAM_ID, QStringLiteral("AMM"), QByteArrayLiteral("amm-idl"));

    const WalletPortfolioResult first = service.refresh(request());

    QCOMPARE(first.status, QStringLiteral("ready"));
    QCOMPARE(first.assets.size(), 1);
    const QVariantMap asset = first.assets.first().toMap();
    QCOMPARE(asset.value(QStringLiteral("definitionId")).toString(), DEFINITION_ID);
    QCOMPARE(asset.value(QStringLiteral("displayDefinitionId")).toString(), DEFINITION_BASE58);
    QCOMPARE(asset.value(QStringLiteral("balance")).toString(), QStringLiteral("25"));
    QCOMPARE(first.presentations.size(), 3);
    const auto holding = std::find_if(
        first.presentations.cbegin(), first.presentations.cend(),
        [](const WalletAccountPresentation& item) { return item.address == HOLDING_ID; });
    QVERIFY(holding != first.presentations.cend());
    QVERIFY(holding->hiddenFromAccounts);
    const int firstDecodeCalls = decodeCalls;
    QVERIFY(firstDecodeCalls > 0);

    const WalletPortfolioResult renamed = service.refresh(request(QStringLiteral("Renamed")));

    QCOMPARE(decodeCalls, firstDecodeCalls);
    QCOMPARE(renamed.status, QStringLiteral("ready"));
    QCOMPARE(renamed.assets.first().toMap().value(QStringLiteral("name")).toString(),
             QStringLiteral("Renamed"));
}

void WalletPortfolioServiceTest::combinesActorPresentationsWithoutHidingTheAddress()
{
    int decodeCalls = 0;
    WalletPortfolioService service(decoder(&decodeCalls));
    service.registerProgram(AMM_PROGRAM_ID, QStringLiteral("AMM"), QByteArrayLiteral("amm-idl"));
    WalletPortfolioRequest input = request();
    input.publicAccountReads = {
        read(HOLDING_ID, TOKEN_PROGRAM_ID, QStringLiteral("holding")),
    };
    input.publicAccountReads.first().actorStates.append({ AMM_PROGRAM_ID, QStringLiteral("amm") });

    const WalletPortfolioResult result = service.refresh(input);

    QCOMPARE(result.status, QStringLiteral("ready"));
    QCOMPARE(result.assets.first().toMap().value(QStringLiteral("balance")).toString(),
             QStringLiteral("25"));
    QCOMPARE(result.presentations.size(), 1);
    const auto& presentation = result.presentations.first();
    QCOMPARE(presentation.address, HOLDING_ID);
    QVERIFY(!presentation.hiddenFromAccounts);
    QVERIFY(presentation.programOwner.isEmpty());
    const QJsonObject states = QJsonDocument::fromJson(presentation.decodedData.toUtf8()).object();
    QCOMPARE(states.value(TOKEN_PROGRAM_ID).toObject().value(QStringLiteral("state")),
             tokenHolding().value);
    QCOMPARE(states.value(AMM_PROGRAM_ID).toObject().value(QStringLiteral("state")),
             ammAccount().value);
    QCOMPARE(decodeCalls, 2);

    input.publicAccountReads.first().actorStates.last().dataHex = QStringLiteral("updated");
    service.refresh(input);
    QCOMPARE(decodeCalls, 3);
}

void WalletPortfolioServiceTest::distinguishesNativeBalanceFromTokenStateInTheCache()
{
    int decodeCalls = 0;
    WalletPortfolioService service(decoder(&decodeCalls));
    WalletPortfolioRequest input = request();
    input.publicAccountReads = {
        read(HOLDING_ID, TOKEN_PROGRAM_ID, QStringLiteral("holding")),
    };
    QVERIFY(service.refresh(input).presentations.first().hiddenFromAccounts);
    input.publicAccountReads.first().balanceHex = QStringLiteral("01000000000000000000000000000000");
    const WalletPortfolioResult result = service.refresh(input);
    QCOMPARE(decodeCalls, 1);
    QCOMPARE(result.status, QStringLiteral("ready"));
    QVERIFY(!result.presentations.first().hiddenFromAccounts);
    QCOMPARE(result.presentations.first().programOwner, TOKEN_PROGRAM_ID);
}

void WalletPortfolioServiceTest::sumsHoldingsWithoutFloatingPointLoss()
{
    int decodeCalls = 0;
    WalletDecodedAccount second = tokenHolding();
    second.id = QString(64, QLatin1Char('7'));
    QJsonObject fields = second.value.toObject();
    fields.insert(QStringLiteral("balance"), QStringLiteral("123456789000000000000000000099"));
    second.value = fields;
    WalletPortfolioService service(decoder(&decodeCalls, second));
    WalletPortfolioRequest input = request();
    input.publicAccountReads.append(read(second.id, TOKEN_PROGRAM_ID, QStringLiteral("second")));

    const WalletPortfolioResult result = service.refresh(input);
    QCOMPARE(result.status, QStringLiteral("ready"));
    QCOMPARE(result.assets.first().toMap().value(QStringLiteral("balance")).toString(),
             QStringLiteral("123456789000000000000000000124"));
}

void WalletPortfolioServiceTest::retriesAfterDecoderFailure()
{
    int decodeCalls = 0;
    WalletPortfolioService service(
        [&](const QByteArray& idl, const QVector<WalletActorRead>& reads) {
            if (decodeCalls == 0) {
                ++decodeCalls;
                return WalletDecodeResult { QStringLiteral("error"),
                                            QStringLiteral("decoder_unavailable"), {} };
            }
            return decoder(&decodeCalls)(idl, reads);
        });

    const WalletPortfolioResult failed = service.refresh(request());
    QCOMPARE(failed.status, QStringLiteral("partial"));
    QVERIFY(failed.assets.first().toMap().value(QStringLiteral("balance")).toString().isEmpty());
    QCOMPARE(service.refresh(request()).status, QStringLiteral("ready"));
    QCOMPARE(decodeCalls, 2);
}

void WalletPortfolioServiceTest::rejectsMalformedHolding()
{
    int decodeCalls = 0;
    WalletDecodedAccount malformed = tokenHolding();
    malformed.accountIds.clear();
    WalletPortfolioService service(decoder(&decodeCalls, malformed));
    const WalletPortfolioResult result = service.refresh(request());

    QCOMPARE(result.status, QStringLiteral("partial"));
    QCOMPARE(result.error, QStringLiteral("holding_decode_failed"));
    const QVariantMap asset = result.assets.first().toMap();
    QCOMPARE(asset.value(QStringLiteral("status")).toString(), QStringLiteral("unavailable"));
    QVERIFY(asset.value(QStringLiteral("balance")).toString().isEmpty());
}

void WalletPortfolioServiceTest::exposesPerAccountDecodeFailure_data()
{
    QTest::addColumn<QString>("accountId");
    QTest::addColumn<QString>("decodeStatus");
    QTest::addColumn<QString>("portfolioError");
    QTest::addColumn<QString>("balance");
    QTest::newRow("unknown-token-account") << HOLDING_ID << QStringLiteral("unknown_type")
        << QStringLiteral("holding_decode_failed") << QString();
    QTest::newRow("invalid-token-data") << HOLDING_ID << QStringLiteral("invalid_data")
        << QStringLiteral("holding_decode_failed") << QString();
    QTest::newRow("unknown-amm-account") << AMM_ACCOUNT_ID << QStringLiteral("unknown_type")
        << QStringLiteral("program_decode_failed") << QStringLiteral("25");
}

void WalletPortfolioServiceTest::exposesPerAccountDecodeFailure()
{
    QFETCH(QString, accountId);
    QFETCH(QString, decodeStatus);
    QFETCH(QString, portfolioError);
    QFETCH(QString, balance);
    WalletDecodedAccount failed;
    failed.id = accountId;
    failed.status = decodeStatus;
    int decodeCalls = 0;
    WalletPortfolioService service(decoder(&decodeCalls, failed));
    service.registerProgram(AMM_PROGRAM_ID, QStringLiteral("AMM"), QByteArrayLiteral("amm-idl"));

    const WalletPortfolioResult result = service.refresh(request());

    QCOMPARE(result.status, QStringLiteral("partial"));
    QCOMPARE(result.error, portfolioError);
    const QVariantMap asset = result.assets.first().toMap();
    QCOMPARE(asset.value(QStringLiteral("status")).toString(),
             balance.isEmpty() ? QStringLiteral("unavailable") : QStringLiteral("ready"));
    QCOMPARE(asset.value(QStringLiteral("balance")).toString(), balance);
}

void WalletPortfolioServiceTest::keepsUnlistedHoldingVisibleWithoutAddingAnAsset()
{
    WalletDecodedAccount unlisted = tokenHolding();
    unlisted.id = QString(64, QLatin1Char('1'));
    const QString unlistedDefinition(64, QLatin1Char('2'));
    unlisted.accountIds.insert(QStringLiteral("definition"), unlistedDefinition);
    WalletPortfolioRequest input = request();
    input.publicAccountReads.append(read(unlisted.id, TOKEN_PROGRAM_ID, QStringLiteral("unlisted")));
    int decodeCalls = 0;
    WalletPortfolioService service(decoder(&decodeCalls, unlisted));

    const WalletPortfolioResult result = service.refresh(input);

    QCOMPARE(result.status, QStringLiteral("ready"));
    QCOMPARE(result.assets.size(), 1);
    const QVariantMap listed = result.assets.first().toMap();
    QCOMPARE(listed.value(QStringLiteral("definitionId")).toString(), DEFINITION_ID);
    QCOMPARE(listed.value(QStringLiteral("balance")).toString(), QStringLiteral("25"));
    const auto presentation = std::find_if(
        result.presentations.cbegin(), result.presentations.cend(),
        [&unlisted](const WalletAccountPresentation& item) { return item.address == unlisted.id; });
    QVERIFY(presentation != result.presentations.cend());
    QCOMPARE(presentation->kind, QStringLiteral("token_holding"));
    QCOMPARE(presentation->definitionId, unlistedDefinition);
    QVERIFY(!presentation->hiddenFromAccounts);
    QCOMPARE(QJsonDocument::fromJson(presentation->decodedData.toUtf8()).object(),
             unlisted.value.toObject());
}

void WalletPortfolioServiceTest::presentsActorsWithoutARegistry()
{
    int decodeCalls = 0;
    WalletPortfolioService service(decoder(&decodeCalls));
    service.registerProgram(AMM_PROGRAM_ID, QStringLiteral("AMM"), QByteArrayLiteral("amm-idl"));
    WalletPortfolioRequest input = request();
    input.tokenDefinitionIds.clear();
    input.tokens.clear();

    const WalletPortfolioResult result = service.refresh(input);

    QCOMPARE(result.status, QStringLiteral("ready"));
    QVERIFY(result.error.isEmpty());
    QVERIFY(result.assets.isEmpty());
    QCOMPARE(result.presentations.size(), 3);
    QCOMPARE(result.presentations.at(0).accountType, QStringLiteral("TokenDefinition"));
    QCOMPARE(result.presentations.at(1).accountType, QStringLiteral("TokenHolding"));
    QVERIFY(!result.presentations.at(1).hiddenFromAccounts);
    QCOMPARE(result.presentations.at(2).accountType, QStringLiteral("PoolDefinition"));
}

void WalletPortfolioServiceTest::exposesUnreadPublicAccountWithoutZeroBalance()
{
    int decodeCalls = 0;
    WalletPortfolioService service(decoder(&decodeCalls));
    WalletPortfolioRequest input = request();
    for (WalletAccountRead& account : input.publicAccountReads) {
        if (account.accountId == HOLDING_ID)
            account = WalletAccountRead { HOLDING_ID };
    }

    const WalletPortfolioResult result = service.refresh(input);

    QCOMPARE(result.status, QStringLiteral("partial"));
    QCOMPARE(result.error, QStringLiteral("public_account_read_failed"));
    const QVariantMap asset = result.assets.first().toMap();
    QCOMPARE(asset.value(QStringLiteral("status")).toString(), QStringLiteral("unavailable"));
    QVERIFY(asset.value(QStringLiteral("balance")).toString().isEmpty());
}

void WalletPortfolioServiceTest::exposesUnresolvedDefinitions()
{
    int decodeCalls = 0;
    WalletPortfolioService service(decoder(&decodeCalls));
    WalletPortfolioRequest input = request();
    input.tokens.clear();

    const WalletPortfolioResult result = service.refresh(input);

    QCOMPARE(result.status, QStringLiteral("error"));
    QCOMPARE(result.error, QStringLiteral("definitions_unavailable"));
    QCOMPARE(result.assets.size(), 1);
    QCOMPARE(result.assets.first().toMap().value(QStringLiteral("status")).toString(),
             QStringLiteral("unavailable"));
}

QTEST_GUILESS_MAIN(WalletPortfolioServiceTest)
#include "WalletPortfolioServiceTest.moc"
