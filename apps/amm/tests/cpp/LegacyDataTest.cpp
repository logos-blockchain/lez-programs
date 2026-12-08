#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QtTest>

#include "LegacyData.h"
#include "RegistryLoader.h"

// The files the backend kept in ui-host reach the core module's data folder.
class LegacyDataTest : public QObject {
    Q_OBJECT

private slots:
    void init();
    void copiesAFileOnce();
    void keepsAnExistingFile();
    void doesNotFollowALink();
    void skipsAMissingFile();
    void uiHostDirFollowsTheOverride();
    void copiedRegistryCacheServesAnOfflineStart();

private:
    static void write(const QString& path, const QByteArray& body);
    static QByteArray read(const QString& path);

    QTemporaryDir m_dir;
};

void LegacyDataTest::init()
{
    QVERIFY(m_dir.isValid());
    QDir(m_dir.path()).removeRecursively();
    QDir().mkpath(m_dir.path());
    qunsetenv("AMM_UI_HOST_DATA_DIR");
    qunsetenv("AMM_REGISTRY_URL");
    qunsetenv("AMM_NETWORK");
    qunsetenv("TOKENS_CONFIG");
    qunsetenv("AMM_POOLS_CONFIG");
}

void LegacyDataTest::write(const QString& path, const QByteArray& body)
{
    QDir().mkpath(QFileInfo(path).absolutePath());
    QFile file(path);
    QVERIFY(file.open(QIODevice::WriteOnly | QIODevice::Truncate));
    file.write(body);
}

QByteArray LegacyDataTest::read(const QString& path)
{
    QFile file(path);
    return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

void LegacyDataTest::copiesAFileOnce()
{
    const QString from = m_dir.filePath("ui-host/amm-registry-cache.json");
    const QString to = m_dir.filePath("module/data/amm-registry-cache.json");
    write(from, "old");
    QVERIFY(LegacyData::copyOnce(from, to));
    QCOMPARE(read(to), QByteArray("old"));
    QVERIFY(QFile::exists(from));
    QVERIFY(!LegacyData::copyOnce(from, to));
}

void LegacyDataTest::keepsAnExistingFile()
{
    const QString from = m_dir.filePath("ui-host/amm-custom-tokens.json");
    const QString to = m_dir.filePath("module/amm-custom-tokens.json");
    write(from, "old");
    write(to, "new");
    QVERIFY(!LegacyData::copyOnce(from, to));
    QCOMPARE(read(to), QByteArray("new"));
}

void LegacyDataTest::doesNotFollowALink()
{
#ifdef Q_OS_WIN
    QSKIP("symlinks need privileges on Windows");
#endif
    const QString outside = m_dir.filePath("outside/tokens.json");
    const QString from = m_dir.filePath("ui-host/amm-custom-tokens.json");
    const QString to = m_dir.filePath("module/amm-custom-tokens.json");
    write(outside, "outside");
    QDir().mkpath(m_dir.filePath("ui-host"));
    QVERIFY(QFile::link(outside, from));
    QVERIFY(!LegacyData::copyOnce(from, to));
    QVERIFY(!QFile::exists(to));
}

void LegacyDataTest::skipsAMissingFile()
{
    QVERIFY(!LegacyData::copyOnce(m_dir.filePath("ui-host/none.json"), m_dir.filePath("module/none.json")));
    QVERIFY(!QFile::exists(m_dir.filePath("module/none.json")));
}

void LegacyDataTest::uiHostDirFollowsTheOverride()
{
    QVERIFY(LegacyData::uiHostDir().endsWith(QStringLiteral("Logos/ui-host")));
    qputenv("AMM_UI_HOST_DATA_DIR", m_dir.path().toLocal8Bit());
    QCOMPARE(LegacyData::uiHostDir(), m_dir.path());
}

// A user upgrading offline still has the networks the old backend cached.
void LegacyDataTest::copiedRegistryCacheServesAnOfflineStart()
{
    // Nothing listens on port 9 (discard): the fetch fails, so only the cache can serve.
    const QString url = QStringLiteral("http://127.0.0.1:9/registry.json");
    const QJsonObject registry{
        {QStringLiteral("networks"), QJsonArray{QJsonObject{
            {QStringLiteral("id"), QStringLiteral("testnet")},
            {QStringLiteral("programIds"), QJsonObject{{QStringLiteral("amm"), QStringLiteral("cached-program")}}},
        }}},
    };
    const QJsonObject cache{{QStringLiteral("url"), url}, {QStringLiteral("registry"), registry}};
    const QString legacy = m_dir.filePath("ui-host/amm-registry-cache.json");
    write(legacy, QJsonDocument(cache).toJson(QJsonDocument::Compact));

    RegistryLoader loader;
    loader.setCacheDir(m_dir.filePath("module"));
    QVERIFY(LegacyData::copyOnce(legacy, loader.cachePath()));
    loader.setConfiguredUrl(url);
    QSignalSpy changed(&loader, &RegistryLoader::changed);
    loader.refresh();
    QTRY_VERIFY_WITH_TIMEOUT(loader.source() == QStringLiteral("cache"), 10000);
    QCOMPARE(loader.activeAmmProgramId(), QStringLiteral("cached-program"));
    QCOMPARE(loader.networks().size(), 1);
}

QTEST_GUILESS_MAIN(LegacyDataTest)
#include "LegacyDataTest.moc"
