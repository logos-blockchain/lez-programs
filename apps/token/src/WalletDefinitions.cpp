#include "WalletDefinitions.h"

#include <QMap>
#include <QVariant>
#include <QVariantList>

namespace token_ui {

QVariantMap errorResult(const QString& error)
{
    return {
        { QStringLiteral("status"), QStringLiteral("error") },
        { QStringLiteral("error"), error },
    };
}

bool succeeded(const QVariantMap& result)
{
    return result.value(QStringLiteral("status")).toString() == QStringLiteral("ok");
}

namespace {

QString displayMetadataStandard(const QString& standard)
{
    if (standard.isEmpty())
        return {};
    QString display = standard.toLower();
    display[0] = display.at(0).toUpper();
    return display;
}

// QML's holding roles: "fungible" for token holdings, "nftMaster" and "nftPrintedCopy" for
// the NFT module's masters and copies.
QVariantMap normalizeHolding(const QVariantMap& account)
{
    const QString kind = account.value(QStringLiteral("kind")).toString();
    QVariantMap holding {
        { QStringLiteral("id"), account.value(QStringLiteral("accountId")) },
        { QStringLiteral("wallet"), QStringLiteral("connected wallet") },
    };

    if (kind == QStringLiteral("fungible")) {
        const QString balance = account.value(QStringLiteral("balanceRaw")).toString();
        holding.insert(QStringLiteral("role"), kind);
        holding.insert(QStringLiteral("rawBalance"), balance);
        holding.insert(QStringLiteral("displayBalance"), balance);
    } else if (kind == QStringLiteral("master")) {
        holding.insert(QStringLiteral("role"), QStringLiteral("nftMaster"));
        holding.insert(QStringLiteral("printBalance"),
                      account.value(QStringLiteral("printBalanceRaw")).toString());
    } else if (kind == QStringLiteral("copy")) {
        holding.insert(QStringLiteral("role"), QStringLiteral("nftPrintedCopy"));
        holding.insert(QStringLiteral("owned"), account.value(QStringLiteral("owned")));
    } else {
        holding.insert(QStringLiteral("role"), kind);
    }

    return holding;
}

// Compares two decimal raw amounts (no sign, no leading zeros) without overflowing.
bool rawAmountLess(const QString& left, const QString& right)
{
    if (left.size() != right.size())
        return left.size() < right.size();
    return left < right;
}

// The holding a record shows: the one of its primary role (the master for an NFT) with the
// largest balance, so a drained master left after a transfer within the wallet, or a copy,
// doesn't stand in for it. The first holding when none has that role.
QVariantMap primaryHolding(const QVariantList& holdings, bool nft)
{
    const QString role = nft ? QStringLiteral("nftMaster") : QStringLiteral("fungible");
    const QString balanceKey = nft ? QStringLiteral("printBalance") : QStringLiteral("rawBalance");
    QVariantMap best;
    for (const QVariant& value : holdings) {
        const QVariantMap holding = value.toMap();
        if (holding.value(QStringLiteral("role")).toString() != role)
            continue;
        if (best.isEmpty()
            || rawAmountLess(best.value(balanceKey).toString(),
                             holding.value(balanceKey).toString())) {
            best = holding;
        }
    }
    if (best.isEmpty() && !holdings.isEmpty())
        return holdings.first().toMap();
    return best;
}

// One module's wallet accounts, grouped by definition (keyed by hex id): the definitions
// the wallet holds or holds a holding of, and the holdings of each.
struct WalletAccountsByDefinition {
    QMap<QString, QString> definitionIds;
    QMap<QString, QVariantList> holdings;
};

WalletAccountsByDefinition groupByDefinition(const QVariantList& accounts)
{
    WalletAccountsByDefinition grouped;
    for (const QVariant& value : accounts) {
        const QVariantMap account = value.toMap();
        const QString accountType = account.value(QStringLiteral("accountType")).toString();

        if (accountType == QStringLiteral("definition")) {
            const QString accountId = account.value(QStringLiteral("accountId")).toString();
            const QString accountHex = account.value(QStringLiteral("accountIdHex")).toString();
            const QString key = accountHex.isEmpty() ? accountId : accountHex;
            if (!key.isEmpty())
                grouped.definitionIds.insert(key, accountId);
            continue;
        }

        if (accountType != QStringLiteral("holding"))
            continue;
        const QString definitionId = account.value(QStringLiteral("definitionId")).toString();
        const QString definitionHex = account.value(QStringLiteral("definitionIdHex")).toString();
        const QString key = definitionHex.isEmpty() ? definitionId : definitionHex;
        if (key.isEmpty())
            continue;
        if (!grouped.definitionIds.contains(key))
            grouped.definitionIds.insert(key, definitionId);
        grouped.holdings[key].append(account);
    }
    return grouped;
}

QVariantMap fungibleRecord(const QVariantMap& raw)
{
    const QString id = raw.value(QStringLiteral("accountId")).toString();
    const QString authority = raw.value(QStringLiteral("mintAuthorityId")).toString();
    const QString supply = raw.value(QStringLiteral("totalSupplyRaw")).toString();
    const QString authorityMode = authority.isEmpty()
        ? QStringLiteral("fixed")
        : authority == id ? QStringLiteral("self") : QStringLiteral("external");

    return {
        { QStringLiteral("type"), QStringLiteral("fungible") },
        { QStringLiteral("rawSupply"), supply },
        { QStringLiteral("displaySupply"), supply },
        { QStringLiteral("inferredDecimals"), QString() },
        { QStringLiteral("authorityMode"), authorityMode },
        { QStringLiteral("authority"), authority },
        { QStringLiteral("authorityLabel"), QString() },
        { QStringLiteral("printableCopies"), QVariant() },
        { QStringLiteral("masterHolding"), QVariant() },
        { QStringLiteral("instruction"), QStringLiteral("createFungible") },
        { QStringLiteral("definition"), QVariantMap {
            { QStringLiteral("totalSupplyRaw"), supply },
            { QStringLiteral("mintAuthority"), authority },
        } },
    };
}

QVariantMap nftRecord(const QVariantMap& raw)
{
    const QString printableSupply = raw.value(QStringLiteral("printableSupplyRaw")).toString();
    const QVariantMap rawMetadata = raw.value(QStringLiteral("metadata")).toMap();
    const QString standard =
        displayMetadataStandard(rawMetadata.value(QStringLiteral("standard")).toString());
    const QVariant uri = rawMetadata.value(QStringLiteral("uri"));
    const QVariant creators = rawMetadata.value(QStringLiteral("creators"));

    return {
        { QStringLiteral("type"), QStringLiteral("nonFungible") },
        { QStringLiteral("rawSupply"), QVariant() },
        { QStringLiteral("displaySupply"), QVariant() },
        { QStringLiteral("inferredDecimals"), QVariant() },
        { QStringLiteral("authorityMode"), QStringLiteral("masterHolding") },
        { QStringLiteral("authority"), QVariant() },
        { QStringLiteral("authorityLabel"), QString() },
        { QStringLiteral("printableCopies"), printableSupply },
        { QStringLiteral("masterHolding"), QVariant() },
        { QStringLiteral("instruction"), QStringLiteral("createNft") },
        { QStringLiteral("metadata"), QVariantMap {
            { QStringLiteral("standard"), standard },
            { QStringLiteral("uri"), uri },
            { QStringLiteral("creators"), creators },
        } },
        { QStringLiteral("metadataStandard"), standard },
        { QStringLiteral("metadataUri"), uri },
        { QStringLiteral("creators"), creators },
        { QStringLiteral("definition"), QVariantMap {
            { QStringLiteral("printableSupply"), printableSupply },
        } },
    };
}

// Joins one module's wallet accounts with its definition reads into QML records. False
// (with `error`) only when the module itself failed; definitions that no longer read are
// skipped.
template <typename Inspect, typename MakeRecord>
bool appendDefinitionRecords(const QVariantMap& accountsResult, Inspect inspect,
                             MakeRecord makeRecord, QVariantList& records, QString& error)
{
    if (!succeeded(accountsResult)) {
        error = accountsResult.value(QStringLiteral("error")).toString();
        return false;
    }

    const WalletAccountsByDefinition grouped =
        groupByDefinition(accountsResult.value(QStringLiteral("accounts")).toList());
    for (auto definition = grouped.definitionIds.cbegin();
         definition != grouped.definitionIds.cend(); ++definition) {
        const QVariantMap inspected = inspect(definition.value());
        if (!succeeded(inspected)) {
            const QString inspectError = inspected.value(QStringLiteral("error")).toString();
            if (inspectError == QStringLiteral("backend_error")) {
                error = inspectError;
                return false;
            }
            continue;
        }

        const QVariantMap raw = inspected.value(QStringLiteral("definition")).toMap();
        if (raw.isEmpty())
            continue;

        const QString id = raw.value(QStringLiteral("accountId")).toString();
        const QString idHex = raw.value(QStringLiteral("accountIdHex")).toString();
        QVariantMap record = makeRecord(raw);
        record.insert(QStringLiteral("id"), id);
        record.insert(QStringLiteral("name"), raw.value(QStringLiteral("name")));
        record.insert(QStringLiteral("symbol"), QString());
        record.insert(QStringLiteral("definitionId"), id);
        record.insert(QStringLiteral("definitionHex"), idHex);
        record.insert(QStringLiteral("metadataId"), QString());
        record.insert(QStringLiteral("source"), QStringLiteral("network"));

        QVariantMap normalizedDefinition = record.value(QStringLiteral("definition")).toMap();
        normalizedDefinition.insert(QStringLiteral("id"), id);
        normalizedDefinition.insert(QStringLiteral("hex"), idHex);
        normalizedDefinition.insert(QStringLiteral("name"), raw.value(QStringLiteral("name")));
        normalizedDefinition.insert(QStringLiteral("type"), record.value(QStringLiteral("type")));
        record.insert(QStringLiteral("definition"), normalizedDefinition);

        QVariantList normalizedHoldings;
        for (const QVariant& holdingValue : grouped.holdings.value(definition.key()))
            normalizedHoldings.append(normalizeHolding(holdingValue.toMap()));
        record.insert(QStringLiteral("holdings"), normalizedHoldings);

        const bool nft = record.value(QStringLiteral("type")).toString() == QStringLiteral("nonFungible");
        const QVariantMap holding = primaryHolding(normalizedHoldings, nft);
        if (!holding.isEmpty())
            record.insert(QStringLiteral("holding"), holding);
        record.insert(QStringLiteral("holdingId"), holding.value(QStringLiteral("id")).toString());
        if (nft && holding.value(QStringLiteral("role")).toString() == QStringLiteral("nftMaster"))
            record.insert(QStringLiteral("masterHolding"), holding.value(QStringLiteral("id")));

        records.append(record);
    }
    return true;
}

}  // namespace

QVariantMap walletDefinitions(const ModuleReads& tokens, const ModuleReads& nfts)
{

    const QString configMissing = QStringLiteral("config_missing");
    const QString configInvalid = QStringLiteral("config_invalid");
    const auto isConfigError = [&](const QString& error) {
        return error == configMissing || error == configInvalid;
    };

    QVariantList records;
    QString tokenError;
    QString nftError;
    const bool tokensRead = appendDefinitionRecords(
        tokens.walletAccounts(), tokens.inspectDefinition,
        fungibleRecord, records, tokenError);
    if (!tokensRead && !isConfigError(tokenError))
        return errorResult(tokenError);
    const bool nftsRead = appendDefinitionRecords(
        nfts.walletAccounts(), nfts.inspectDefinition,
        nftRecord, records, nftError);
    if (!nftsRead && !isConfigError(nftError))
        return errorResult(nftError);
    if (!tokensRead && !nftsRead)
        return errorResult(nftError == configInvalid ? nftError : tokenError);

    QVariantList unavailable;
    const auto reportInvalid = [&](const QString& program, const QString& error) {
        if (error == configInvalid) {
            unavailable.append(QVariantMap {
                { QStringLiteral("program"), program },
                { QStringLiteral("error"), error },
            });
        }
    };
    reportInvalid(QStringLiteral("Token"), tokenError);
    reportInvalid(QStringLiteral("NFT"), nftError);

    return {
        { QStringLiteral("status"), QStringLiteral("ok") },
        { QStringLiteral("definitions"), records },
        { QStringLiteral("unavailable"), unavailable },
    };
}

}  // namespace token_ui
