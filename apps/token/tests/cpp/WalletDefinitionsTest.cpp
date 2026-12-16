#include <QtTest>

#include "WalletDefinitions.h"

using token_ui::ModuleReads;

namespace {

const QString DEF_HEX = QString(64, QLatin1Char('d'));
const QString OTHER_HEX = QString(64, QLatin1Char('e'));

QVariantMap ok(QVariantMap fields)
{
    fields.insert(QStringLiteral("status"), QStringLiteral("ok"));
    return fields;
}

QVariantMap definitionAccount(const QString& hex)
{
    return { { "accountType", "definition" }, { "accountId", "b58:" + hex },
             { "accountIdHex", hex } };
}

QVariantMap holdingAccount(const QString& definitionHex, const QString& id, QVariantMap fields)
{
    fields.insert("accountType", "holding");
    fields.insert("accountId", id);
    fields.insert("definitionId", "b58:" + definitionHex);
    fields.insert("definitionIdHex", definitionHex);
    return fields;
}

// A module that holds `accounts` and decodes every definition with `definition`'s fields.
struct FakeModule {
    QVariantMap accountsReply;
    QVariantMap inspectReply;
    QMap<QString, QVariantMap> definitions;
    int accountReads = 0;

    static FakeModule holding(const QVariantList& accounts)
    {
        FakeModule module;
        module.accountsReply = ok({ { "accounts", accounts } });
        return module;
    }
    static FakeModule failing(const QString& error)
    {
        FakeModule module;
        module.accountsReply = token_ui::errorResult(error);
        return module;
    }

    ModuleReads reads()
    {
        return {
            [this] { ++accountReads; return accountsReply; },
            [this](const QString& id) {
                if (!inspectReply.isEmpty())
                    return inspectReply;
                const QString hex = id.mid(4);
                QVariantMap definition = definitions.value(hex);
                definition.insert("accountId", id);
                definition.insert("accountIdHex", hex);
                return ok({ { "definition", definition } });
            },
        };
    }
};

QVariantList records(const QVariantMap& result)
{
    return result.value("definitions").toList();
}

QVariantMap only(const QVariantMap& result)
{
    const QVariantList list = records(result);
    if (list.size() != 1)
        qWarning() << "expected one record, got" << list.size();
    return list.value(0).toMap();
}

}  // namespace

class WalletDefinitionsTest : public QObject {
    Q_OBJECT

private slots:
    void fungibleRecordsMapTheAuthority()
    {
        FakeModule tokens = FakeModule::holding({ definitionAccount(DEF_HEX) });
        FakeModule nfts = FakeModule::failing("config_missing");
        for (const auto& [authority, mode] : { std::pair { QString(), "fixed" },
                                               std::pair { "b58:" + DEF_HEX, "self" },
                                               std::pair { QStringLiteral("other"), "external" } }) {
            tokens.definitions[DEF_HEX] = { { "name", "Coin" }, { "totalSupplyRaw", "7" },
                                            { "mintAuthorityId", authority } };
            const QVariantMap record = only(token_ui::walletDefinitions(tokens.reads(), nfts.reads()));
            QCOMPARE(record.value("type").toString(), QStringLiteral("fungible"));
            QCOMPARE(record.value("authorityMode").toString(), QString::fromLatin1(mode));
            QCOMPARE(record.value("rawSupply").toString(), QStringLiteral("7"));
            QCOMPARE(record.value("name").toString(), QStringLiteral("Coin"));
        }
    }

    void holdingsMapToTheirRoles()
    {
        FakeModule tokens = FakeModule::holding(
            { holdingAccount(DEF_HEX, "coin", { { "kind", "fungible" }, { "balanceRaw", "9" } }) });
        FakeModule nfts = FakeModule::holding({
            holdingAccount(OTHER_HEX, "master", { { "kind", "master" }, { "printBalanceRaw", "3" } }),
            holdingAccount(OTHER_HEX, "copy", { { "kind", "copy" }, { "owned", true } }),
        });
        const QVariantMap result = token_ui::walletDefinitions(tokens.reads(), nfts.reads());
        QCOMPARE(records(result).size(), 2);

        const QVariantMap coin = records(result).at(0).toMap();
        const QVariantMap coinHolding = coin.value("holdings").toList().at(0).toMap();
        QCOMPARE(coinHolding.value("role").toString(), QStringLiteral("fungible"));
        QCOMPARE(coinHolding.value("rawBalance").toString(), QStringLiteral("9"));
        QCOMPARE(coin.value("holdingId").toString(), QStringLiteral("coin"));

        const QVariantMap art = records(result).at(1).toMap();
        QCOMPARE(art.value("type").toString(), QStringLiteral("nonFungible"));
        const QVariantList holdings = art.value("holdings").toList();
        QCOMPARE(holdings.at(0).toMap().value("role").toString(), QStringLiteral("nftMaster"));
        QCOMPARE(holdings.at(0).toMap().value("printBalance").toString(), QStringLiteral("3"));
        QCOMPARE(holdings.at(1).toMap().value("role").toString(), QStringLiteral("nftPrintedCopy"));
        QCOMPARE(holdings.at(1).toMap().value("owned").toBool(), true);
    }

    // An account can hold both programs' definitions: one record each.
    void oneAddressCanHoldATokenAndAnNft()
    {
        FakeModule tokens = FakeModule::holding({ definitionAccount(DEF_HEX) });
        tokens.definitions[DEF_HEX] = { { "name", "Coin" } };
        FakeModule nfts = FakeModule::holding({ definitionAccount(DEF_HEX) });
        nfts.definitions[DEF_HEX] = { { "name", "Art" }, { "printableSupplyRaw", "4" },
                                      { "metadata", QVariantMap { { "standard", "SIMPLE" } } } };
        const QVariantList list = records(token_ui::walletDefinitions(tokens.reads(), nfts.reads()));
        QCOMPARE(list.size(), 2);
        QCOMPARE(list.at(0).toMap().value("type").toString(), QStringLiteral("fungible"));
        QCOMPARE(list.at(0).toMap().value("definitionHex").toString(), DEF_HEX);
        QCOMPARE(list.at(1).toMap().value("type").toString(), QStringLiteral("nonFungible"));
        QCOMPARE(list.at(1).toMap().value("definitionHex").toString(), DEF_HEX);
        QCOMPARE(list.at(1).toMap().value("metadataStandard").toString(), QStringLiteral("Simple"));
        QCOMPARE(list.at(1).toMap().value("printableCopies").toString(), QStringLiteral("4"));
    }

    // A transfer within the wallet leaves a drained master behind; a copy may sort first.
    // The record shows the master with the most print balance, for both fields.
    void theFundedMasterStandsForTheNft()
    {
        FakeModule tokens = FakeModule::failing("config_missing");
        FakeModule nfts = FakeModule::holding({
            holdingAccount(OTHER_HEX, "a-copy", { { "kind", "copy" }, { "owned", true } }),
            holdingAccount(OTHER_HEX, "b-drained", { { "kind", "master" }, { "printBalanceRaw", "0" } }),
            holdingAccount(OTHER_HEX, "c-funded", { { "kind", "master" },
                                                    { "printBalanceRaw", "18446744073709551616" } }),
            holdingAccount(OTHER_HEX, "d-small", { { "kind", "master" }, { "printBalanceRaw", "9" } }),
        });
        const QVariantMap record = only(token_ui::walletDefinitions(tokens.reads(), nfts.reads()));
        QCOMPARE(record.value("holdings").toList().size(), 4);
        QCOMPARE(record.value("masterHolding").toString(), QStringLiteral("c-funded"));
        QCOMPARE(record.value("holdingId").toString(), QStringLiteral("c-funded"));
        QCOMPARE(record.value("holding").toMap().value("printBalance").toString(),
                 QStringLiteral("18446744073709551616"));
    }

    void anNftWithOnlyCopiesHasNoMaster()
    {
        FakeModule tokens = FakeModule::failing("config_missing");
        FakeModule nfts = FakeModule::holding(
            { holdingAccount(OTHER_HEX, "copy", { { "kind", "copy" }, { "owned", true } }) });
        const QVariantMap record = only(token_ui::walletDefinitions(tokens.reads(), nfts.reads()));
        QVERIFY(!record.value("masterHolding").isValid() || record.value("masterHolding").isNull());
        QCOMPARE(record.value("holdingId").toString(), QStringLiteral("copy"));
    }

    void anUnconfiguredModuleIsLeftOut()
    {
        FakeModule tokens = FakeModule::failing("config_missing");
        FakeModule nfts = FakeModule::holding({ definitionAccount(DEF_HEX) });
        const QVariantMap result = token_ui::walletDefinitions(tokens.reads(), nfts.reads());
        QVERIFY(token_ui::succeeded(result));
        QCOMPARE(records(result).size(), 1);
        QVERIFY(result.value("unavailable").toList().isEmpty());
    }

    // A misconfigured program is named, so the page can say its assets are missing.
    void aMisconfiguredModuleIsNamed()
    {
        FakeModule tokens = FakeModule::holding({ definitionAccount(DEF_HEX) });
        FakeModule nfts = FakeModule::failing("config_invalid");
        const QVariantMap result = token_ui::walletDefinitions(tokens.reads(), nfts.reads());
        QVERIFY(token_ui::succeeded(result));
        QCOMPARE(records(result).size(), 1);
        const QVariantList unavailable = result.value("unavailable").toList();
        QCOMPARE(unavailable.size(), 1);
        QCOMPARE(unavailable.at(0).toMap().value("program").toString(), QStringLiteral("NFT"));
        QCOMPARE(unavailable.at(0).toMap().value("error").toString(), QStringLiteral("config_invalid"));
    }

    void neitherModuleReadableIsAnError()
    {
        const auto error = [](const QString& token, const QString& nft) {
            FakeModule tokens = FakeModule::failing(token);
            FakeModule nfts = FakeModule::failing(nft);
            return token_ui::walletDefinitions(tokens.reads(), nfts.reads())
                .value("error").toString();
        };
        QCOMPARE(error("config_missing", "config_missing"), QStringLiteral("config_missing"));
        QCOMPARE(error("config_invalid", "config_missing"), QStringLiteral("config_invalid"));
        QCOMPARE(error("config_missing", "config_invalid"), QStringLiteral("config_invalid"));
    }

    // A failed read must not look like a wallet without definitions.
    void aFailedReadFailsTheList()
    {
        {
            FakeModule tokens = FakeModule::failing("backend_error");
            FakeModule nfts = FakeModule::holding({ definitionAccount(DEF_HEX) });
            const QVariantMap result = token_ui::walletDefinitions(tokens.reads(), nfts.reads());
            QCOMPARE(result.value("error").toString(), QStringLiteral("backend_error"));
            QCOMPARE(nfts.accountReads, 0);
        }
        {
            FakeModule tokens = FakeModule::holding({ definitionAccount(DEF_HEX) });
            FakeModule nfts = FakeModule::failing("backend_error");
            const QVariantMap result = token_ui::walletDefinitions(tokens.reads(), nfts.reads());
            QCOMPARE(result.value("error").toString(), QStringLiteral("backend_error"));
        }
        {
            FakeModule tokens = FakeModule::holding({ definitionAccount(DEF_HEX) });
            tokens.inspectReply = token_ui::errorResult("backend_error");
            FakeModule nfts = FakeModule::failing("config_missing");
            const QVariantMap result = token_ui::walletDefinitions(tokens.reads(), nfts.reads());
            QCOMPARE(result.value("error").toString(), QStringLiteral("backend_error"));
        }
    }

    // A definition that no longer decodes (e.g. closed) is skipped, not an error.
    void anUndecodableDefinitionIsSkipped()
    {
        FakeModule tokens = FakeModule::holding({ definitionAccount(DEF_HEX) });
        tokens.inspectReply = token_ui::errorResult("token_program_mismatch");
        FakeModule nfts = FakeModule::holding({ definitionAccount(OTHER_HEX) });
        const QVariantMap result = token_ui::walletDefinitions(tokens.reads(), nfts.reads());
        QVERIFY(token_ui::succeeded(result));
        QCOMPARE(records(result).size(), 1);
        QCOMPARE(only(result).value("type").toString(), QStringLiteral("nonFungible"));
    }
};

QTEST_GUILESS_MAIN(WalletDefinitionsTest)
#include "WalletDefinitionsTest.moc"
