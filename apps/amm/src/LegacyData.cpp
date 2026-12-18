#include "LegacyData.h"

#include <QDebug>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QStandardPaths>

namespace LegacyData {

QString uiHostDir()
{
    const QString override = qEnvironmentVariable("AMM_UI_HOST_DATA_DIR");
    if (!override.isEmpty())
        return override;
#ifdef Q_OS_WIN
    const QString base = qEnvironmentVariable("APPDATA");
#else
    const QString base = QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation);
#endif
    return base.isEmpty() ? QString() : QDir(base).filePath(QStringLiteral("Logos/ui-host"));
}

bool copyOnce(const QString& from, const QString& to)
{
    const QFileInfo source(from);
    if (to.isEmpty() || QFileInfo::exists(to) || source.isSymLink() || !source.isFile())
        return false;
    QDir().mkpath(QFileInfo(to).absolutePath());
    if (!QFile::copy(from, to)) {
        qWarning() << "amm_ui: could not copy" << from << "to" << to;
        return false;
    }
    return true;
}

}
