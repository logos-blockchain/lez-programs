import QtQuick
import QtQuick.Layouts

import Logos.Theme
import Logos.Controls

// A stored field: its name, its value, and a line on what it means.
ColumnLayout {
    id: root

    property string label: ""
    property string value: ""
    property string caption: ""
    property color valueColor: Theme.palette.text
    property bool mono: false
    property int valueElide: Text.ElideMiddle

    Layout.fillWidth: true
    spacing: Theme.spacing.tiny

    LogosText {
        Layout.fillWidth: true
        visible: root.label !== ""
        color: Theme.palette.textTertiary
        font.pixelSize: Theme.typography.secondaryText
        elide: Text.ElideRight
        text: root.label
    }

    LogosText {
        Layout.fillWidth: true
        visible: root.value !== ""
        color: root.valueColor
        elide: root.valueElide
        font.family: root.mono ? Theme.typography.mono : Theme.typography.publicSans
        font.weight: Theme.typography.weightMedium
        text: root.value
    }

    LogosText {
        Layout.fillWidth: true
        visible: root.caption !== ""
        color: Theme.palette.textSecondary
        font.pixelSize: Theme.typography.secondaryText
        wrapMode: Text.Wrap
        text: root.caption
    }
}
