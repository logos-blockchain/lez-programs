#include "WalletPortfolioService.h"

#include <algorithm>
#include <utility>

#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSet>
#include <QVariantMap>

namespace {
QString decodedDataText(const QJsonValue& value)
{
    if (value.isObject()) {
        return QString::fromUtf8(
            QJsonDocument(value.toObject()).toJson(QJsonDocument::Indented)).trimmed();
    }
    if (value.isArray()) {
        return QString::fromUtf8(
            QJsonDocument(value.toArray()).toJson(QJsonDocument::Indented)).trimmed();
    }
    return {};
}

QString decimalAdd(const QString& left, const QString& right)
{
    if (left.isEmpty() || right.isEmpty())
        return {};
    if (!std::all_of(left.cbegin(), left.cend(), [](QChar value) { return value.isDigit(); })
        || !std::all_of(right.cbegin(), right.cend(), [](QChar value) { return value.isDigit(); })) {
        return {};
    }

    QString result;
    result.reserve(std::max(left.size(), right.size()) + 1);
    qsizetype leftIndex = left.size();
    qsizetype rightIndex = right.size();
    int carry = 0;
    while (leftIndex > 0 || rightIndex > 0 || carry > 0) {
        const int leftDigit = leftIndex > 0 ? left.at(--leftIndex).digitValue() : 0;
        const int rightDigit = rightIndex > 0 ? right.at(--rightIndex).digitValue() : 0;
        const int sum = leftDigit + rightDigit + carry;
        result.prepend(QChar(QLatin1Char('0').unicode() + sum % 10));
        carry = sum / 10;
    }
    while (result.size() > 1 && result.startsWith(QLatin1Char('0')))
        result.remove(0, 1);
    return result;
}

WalletPortfolioResult failureResult(const QString& status, const QString& error)
{
    WalletPortfolioResult result;
    result.status = status;
    result.error = error;
    return result;
}
}

struct WalletPortfolioService::State {
    struct Program {
        QString name;
        QByteArray idl;
    };

    struct Token {
        QString id;
        QString displayId;
        QString name;
    };

    struct DecodeCache {
        QByteArray idl;
        QVector<WalletActorRead> reads;
        WalletDecodeResult result;
    };

    explicit State(Decoder decoderFunction)
        : decoder(decoderFunction ? std::move(decoderFunction)
                                  : Decoder(WalletIdlDecoder::decode))
    {
    }

    WalletDecodeResult decode(const QString& programId,
                              const Program& program,
                              const QVector<WalletActorRead>& reads)
    {
        const auto cached = decodedPrograms.constFind(programId);
        if (cached != decodedPrograms.cend()
            && cached->idl == program.idl
            && cached->reads == reads) {
            return cached->result;
        }

        WalletDecodeResult result = decoder(program.idl, reads);
        if (result.ok())
            decodedPrograms.insert(programId, { program.idl, reads, result });
        return result;
    }

    Decoder decoder;
    QHash<QString, Program> programs;
    QHash<QString, DecodeCache> decodedPrograms;
};

WalletPortfolioService::WalletPortfolioService(Decoder decoder)
    : m_state(std::make_unique<State>(std::move(decoder)))
{
}

WalletPortfolioService::~WalletPortfolioService() = default;

void WalletPortfolioService::registerProgram(const QString& programId,
                                             const QString& programName,
                                             const QByteArray& idlJson)
{
    if (programId.isEmpty() || programName.isEmpty() || idlJson.isEmpty())
        return;
    const auto existing = m_state->programs.constFind(programId);
    if (existing != m_state->programs.cend()
        && existing->name == programName
        && existing->idl == idlJson) {
        return;
    }
    m_state->programs.insert(programId, { programName, idlJson });
    m_state->decodedPrograms.remove(programId);
}

WalletPortfolioResult WalletPortfolioService::refresh(
    const WalletPortfolioRequest& request)
{
    if (request.walletFailure != WalletFailure::None)
        return failureResult(QStringLiteral("error"), walletFailureCode(request.walletFailure));
    if (request.tokenProgramId.isEmpty() || request.tokenDefinitionIds.isEmpty()) {
        return failureResult(
            QStringLiteral("blocked"), QStringLiteral("network_context_missing"));
    }
    if (request.tokenIdl.isEmpty())
        return failureResult(QStringLiteral("error"), QStringLiteral("token_idl_missing"));

    QVector<State::Token> tokens;
    QSet<QString> resolvedIds;
    QSet<QString> resolvedTokenIds;
    for (const QVariant& value : request.tokens) {
        const QVariantMap row = value.toMap();
        const QString id = row.value(QStringLiteral("definitionIdHex")).toString();
        const QString displayId = row.value(QStringLiteral("definitionId")).toString();
        if (id.isEmpty() || displayId.isEmpty()
            || resolvedTokenIds.contains(id.toLower())) {
            continue;
        }
        const bool requested = std::any_of(
            request.tokenDefinitionIds.cbegin(),
            request.tokenDefinitionIds.cend(),
            [&id, &displayId](const QString& expected) {
                return expected == displayId
                    || (expected.size() == id.size()
                        && expected.compare(id, Qt::CaseInsensitive) == 0);
            });
        if (!requested) {
            continue;
        }
        QString name = row.value(QStringLiteral("name")).toString().trimmed();
        if (name.isEmpty())
            name = QStringLiteral("Unnamed token");
        tokens.append({ id, displayId, std::move(name) });
        resolvedTokenIds.insert(id.toLower());
        resolvedIds.insert(id);
        resolvedIds.insert(displayId);
    }

    QHash<QString, State::Program> programs = m_state->programs;
    programs.insert(request.tokenProgramId, {
        request.tokenProgramName.isEmpty() ? QStringLiteral("Token")
                                           : request.tokenProgramName,
        request.tokenIdl,
    });

    QHash<QString, QString> tokenNames;
    for (const State::Token& token : tokens)
        tokenNames.insert(token.id.toLower(), token.name);

    WalletPortfolioResult result;
    QHash<QString, QString> balances;
    bool tokenHoldingFailure = false;
    bool unreadPublicAccount = false;
    bool programFailure = false;

    // Decode each program's actors in a single batch. An account may have
    // several independently updated states, including its native balance.
    QHash<QString, QVector<WalletActorRead>> batches;
    for (const WalletAccountRead& read : request.publicAccountReads) {
        if (!read.ok()) {
            unreadPublicAccount = true;
            continue;
        }
        for (const WalletActorState& actor : read.actorStates) {
            if (programs.contains(actor.program))
                batches[actor.program].append({ read.accountId, actor.dataHex });
        }
    }

    QHash<QString, QHash<QString, WalletDecodedAccount>> byAddress;
    for (auto batch = batches.cbegin(); batch != batches.cend(); ++batch) {
        const QString& id = batch.key();
        const auto& reads = batch.value();
        const WalletDecodeResult decoded = m_state->decode(id, programs.value(id), reads);
        const auto markFailure = [&]() {
            programFailure = true;
            if (id == request.tokenProgramId)
                tokenHoldingFailure = true;
        };
        if (!decoded.ok() || decoded.accounts.size() != reads.size()) {
            markFailure();
            continue;
        }
        for (qsizetype index = 0; index < reads.size(); ++index) {
            const WalletDecodedAccount& account = decoded.accounts.at(index);
            if (account.id != reads.at(index).accountId
                || account.status != QStringLiteral("decoded")) {
                markFailure();
                continue;
            }
            byAddress[account.id].insert(id, account);
        }
    }

    for (const WalletAccountRead& read : request.publicAccountReads) {
        const auto decoded = byAddress.constFind(read.accountId);
        if (decoded == byAddress.cend())
            continue;

        WalletAccountPresentation presentation;
        presentation.address = read.accountId;
        const bool multiple = read.actorStates.size() > 1;
        QJsonObject states;
        for (const WalletActorState& actor : read.actorStates) {
            const auto account = decoded->constFind(actor.program);
            if (account == decoded->cend())
                continue;

            const QString programName = programs.value(actor.program).name;
            if (multiple) {
                states.insert(actor.program, QJsonObject {
                    { QStringLiteral("program"), programName },
                    { QStringLiteral("type"), account->typeName },
                    { QStringLiteral("state"), account->value },
                });
            } else {
                presentation.programOwner = actor.program;
                presentation.programName = programName;
                presentation.accountType = account->typeName;
                presentation.decodedData = decodedDataText(account->value);
            }
            if (actor.program != request.tokenProgramId) {
                presentation.kind = QStringLiteral("program");
                presentation.semanticName = account->typeName;
                continue;
            }

            const QJsonObject fields = account->value.toObject();
            if (account->typeName == QStringLiteral("TokenHolding")) {
                const QString definitionId = account->accountIds.value(
                    fields.value(QStringLiteral("definition_id")).toString());
                const QString amount = fields.value(QStringLiteral("balance")).toString();
                const QString total = decimalAdd(
                    balances.value(definitionId, QStringLiteral("0")), amount);
                if (definitionId.isEmpty() || total.isEmpty()) {
                    tokenHoldingFailure = true;
                    continue;
                }
                balances.insert(definitionId, total);
                presentation.kind = QStringLiteral("token_holding");
                presentation.definitionId = definitionId;
                const QString tokenName = tokenNames.value(definitionId);
                if (!tokenName.isEmpty()) {
                    presentation.hiddenFromAccounts = !multiple
                        && read.balanceHex == QString(32, QLatin1Char('0'));
                    presentation.semanticName = tokenName + QStringLiteral(" holding");
                }
            } else if (account->typeName == QStringLiteral("TokenDefinition")) {
                presentation.kind = QStringLiteral("token_definition");
                presentation.semanticName = fields.value(QStringLiteral("name")).toString();
            } else {
                tokenHoldingFailure = true;
            }
        }
        if (multiple) {
            presentation.kind = QStringLiteral("program");
            presentation.semanticName = QStringLiteral("Multiple programs");
            presentation.definitionId.clear();
            presentation.decodedData = decodedDataText(states);
        }
        result.presentations.append(std::move(presentation));
    }

    QVariantList available;
    auto appendAsset = [&result, &available](const QString& id,
                                             const QString& displayId,
                                             const QString& name,
                                             const QString& programOwner,
                                             const QString& balance,
                                             bool unavailable) {
        const bool positive = !unavailable
            && balance != QStringLiteral("0") && !balance.isEmpty();
        QVariantMap asset {
            { QStringLiteral("name"), name },
            { QStringLiteral("symbol"), name },
            { QStringLiteral("balance"), unavailable ? QString() : balance },
            { QStringLiteral("definitionId"), id },
            { QStringLiteral("displayDefinitionId"), displayId },
            { QStringLiteral("programOwner"), programOwner },
            { QStringLiteral("status"), unavailable ? QStringLiteral("unavailable")
                                                       : QStringLiteral("ready") },
            { QStringLiteral("section"), positive ? QStringLiteral("assets")
                                                     : QStringLiteral("available") },
        };
        if (positive)
            result.assets.append(std::move(asset));
        else
            available.append(std::move(asset));
    };

    const bool balancesUnavailable = tokenHoldingFailure || unreadPublicAccount;
    for (const State::Token& token : tokens) {
        appendAsset(token.id,
                    token.displayId,
                    token.name,
                    request.tokenProgramId,
                    balances.value(token.id.toLower(), QStringLiteral("0")),
                    balancesUnavailable);
    }

    QSet<QString> missingIds;
    for (const QString& id : request.tokenDefinitionIds) {
        if (resolvedIds.contains(id)
            || resolvedTokenIds.contains(id.toLower())
            || missingIds.contains(id)) {
            continue;
        }
        missingIds.insert(id);
        appendAsset(id,
                    id,
                    QStringLiteral("Unknown token"),
                    {},
                    {},
                    true);
    }
    result.assets.append(available);

    if (tokens.isEmpty()) {
        result.status = QStringLiteral("error");
        result.error = QStringLiteral("definitions_unavailable");
    } else if (!missingIds.isEmpty() || tokenHoldingFailure || unreadPublicAccount) {
        result.status = QStringLiteral("partial");
        result.error = tokenHoldingFailure
            ? QStringLiteral("holding_decode_failed")
            : unreadPublicAccount
            ? QStringLiteral("public_account_read_failed")
            : QStringLiteral("some_definitions_unavailable");
    } else if (programFailure) {
        result.status = QStringLiteral("partial");
        result.error = QStringLiteral("program_decode_failed");
    } else {
        result.status = QStringLiteral("ready");
    }
    return result;
}
