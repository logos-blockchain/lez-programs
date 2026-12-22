import QtQuick
import QtQuick.Layouts

import Logos.Theme

// A record in the inspector: an inset card; `tint` colours it, as an NFT's is.
Rectangle {
    id: root

    property color tint: "transparent"
    default property alias content: column.data

    Layout.fillWidth: true
    implicitHeight: column.implicitHeight + 2 * Theme.spacing.medium
    radius: Theme.spacing.radiusLarge
    color: root.tint.a > 0 ? Theme.colors.getColor(root.tint, 0.08) : Theme.palette.backgroundInset
    border.color: root.tint.a > 0 ? Theme.colors.getColor(root.tint, 0.4) : Theme.palette.borderSubtle
    border.width: Theme.size.borderWidth

    ColumnLayout {
        id: column

        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: Theme.spacing.medium
        spacing: Theme.spacing.small
    }
}
