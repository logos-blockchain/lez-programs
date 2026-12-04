import QtQuick

import Logos.Theme

Rectangle {
    required property var theme

    implicitWidth: 480
    radius: Theme.spacing.radiusXlarge
    color: theme.colors.cardBg
    border.color: theme.colors.border
    border.width: Theme.size.borderWidth
}
