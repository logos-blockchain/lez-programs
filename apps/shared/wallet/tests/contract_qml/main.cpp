#include <QMetaProperty>
#include <QQmlEngine>
#include <QTimer>
#include <QtQuickTest/quicktest.h>

#include <utility>

// Built once per app backend: WalletControl against each app's QtRO contract.
#ifdef WALLET_CONTRACT_TOKEN
#include "rep_TokenUiBackend_replica.h"
using ContractReplica = TokenUiBackendReplica;
#else
#include "rep_AmmUiBackend_replica.h"
using ContractReplica = AmmUiBackendReplica;
#endif

// Keep the properties and change signals identical to the production replica.
// Only the wallet operation and delivery of remote property updates are faked.
class WalletReplica : public ContractReplica
{
    Q_OBJECT
    Q_PROPERTY(QString lastPassword MEMBER m_lastPassword)
    Q_PROPERTY(int cancelCalls MEMBER m_cancelCalls)

public:
    explicit WalletReplica(QObject* parent = nullptr)
    {
        setParent(parent);
        deliverProperty("walletExists", true);
        deliverProperty("syncStatus", QStringLiteral("closed"));
    }

    Q_INVOKABLE bool openExisting()
    {
        QTimer::singleShot(0, this, [this] {
            deliverProperty("initialSync", true);
            deliverProperty("syncStatus", QStringLiteral("opening"));
        });
        return true;
    }

    Q_INVOKABLE bool openExistingWithPassword(const QString& password)
    {
        m_lastPassword = password;
        return openExisting();
    }

    Q_INVOKABLE void cancelSync()
    {
        ++m_cancelCalls;
    }

    Q_INVOKABLE void reportSync(int current, int target)
    {
        deliverProperty("syncProgressKnown", true);
        deliverProperty("syncCurrentBlock", current);
        deliverProperty("syncTargetBlock", target);
        deliverProperty("syncRemainingBlocks", target - current);
        deliverProperty("syncStatus", QStringLiteral("syncing"));
    }

    Q_INVOKABLE void completeOpen(const QString& status, const QString& error = {})
    {
        deliverProperty("syncError", error);
        deliverProperty("isWalletOpen", status == QStringLiteral("ready"));
        deliverProperty("initialSync", false);
        deliverProperty("syncStatus", status);
    }

private:
    QString m_lastPassword;
    int m_cancelCalls = 0;
    void deliverProperty(const char* name, const QVariant& value)
    {
        const QMetaObject& contract = ContractReplica::staticMetaObject;
        const int propertyIndex = contract.indexOfProperty(name);
        if (propertyIndex < contract.propertyOffset())
            return;

        QVariantList values;
        for (int i = contract.propertyOffset(); i < contract.propertyCount(); ++i)
            values.append(i == propertyIndex ? value : propAsVariant(i - contract.propertyOffset()));
        setProperties(std::move(values));

        const QMetaProperty property = contract.property(propertyIndex);
        property.notifySignal().invoke(this, QGenericArgument(property.typeName(), value.constData()));
    }
};

class WalletContractTestSetup : public QObject
{
    Q_OBJECT

public slots:
    void applicationAvailable()
    {
        qmlRegisterType<WalletReplica>("WalletContractTest", 1, 0, "WalletReplica");
    }
};

QUICK_TEST_MAIN_WITH_SETUP(wallet_contract_qml, WalletContractTestSetup)

#include "main.moc"
