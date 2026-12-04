import QtQuick
import QtQuick.Layouts

import Logos.Theme
import Logos.Controls

// A titled read-only card: a small section heading over a column of rows.
// Children go straight into the body column, so callers just declare their rows.
Rectangle {
    id: root

    required property var theme
    property string title: ""
    property int contentSpacing: Theme.spacing.medium
    default property alias content: body.data

    implicitHeight: layout.implicitHeight + 2 * Theme.spacing.xlarge
    radius: Theme.spacing.radiusXlarge
    color: root.theme.colors.cardBg
    border.color: root.theme.colors.border
    border.width: Theme.size.borderWidth

    ColumnLayout {
        id: layout

        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.leftMargin: Theme.spacing.xlarge
        anchors.rightMargin: Theme.spacing.xlarge
        anchors.topMargin: Theme.spacing.xlarge
        spacing: Theme.spacing.large

        LogosText {
            Layout.fillWidth: true
            text: root.title
            color: root.theme.colors.textSecondary
            font.pixelSize: Theme.typography.secondaryText
            font.weight: Theme.typography.weightBold
            elide: Text.ElideRight
        }

        ColumnLayout {
            id: body

            Layout.fillWidth: true
            spacing: root.contentSpacing
        }
    }
}
