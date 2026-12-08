#ifndef AMM_LEGACY_DATA_H
#define AMM_LEGACY_DATA_H

#include <QString>

// The files the backend kept while it ran in ui-host, before it ran as the core
// module amm_ui_backend with its own data folder.
namespace LegacyData {

// ui-host's AppDataLocation, "Logos/ui-host" (the roaming folder on Windows), or
// AMM_UI_HOST_DATA_DIR when set (tests). Empty when the platform has none.
QString uiHostDir();

// Copies `from` to `to` when `to` doesn't exist yet and `from` is a regular file,
// not a link: only the file the old backend wrote. Copied, not moved: an older
// version still reads the old one. True when it copied.
bool copyOnce(const QString& from, const QString& to);

}

#endif // AMM_LEGACY_DATA_H
