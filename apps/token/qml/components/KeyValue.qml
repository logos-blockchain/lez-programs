import QtQuick
import QtQuick.Layouts

import Logos.Theme
import Logos.Controls
import Logos.Layouts

// A label and its value on one line, the value at the end; where the line is
// short of room, the value goes under the label and elides.
LogosItemLayout {
    id: root

    property string label: ""
    property string value: ""
    property color valueColor: Theme.palette.text
    property bool mono: false
    property int valueElide: Text.ElideRight

    LogosText {
        text: root.label
        color: Theme.palette.textSecondary
        elide: Text.ElideRight
    }

    meta: [
        LogosText {
            Layout.fillWidth: true
            text: root.value
            color: root.valueColor
            elide: root.valueElide
            horizontalAlignment: root.wrapped ? Text.AlignLeft : Text.AlignRight
            font.family: root.mono ? Theme.typography.mono : Theme.typography.publicSans
            font.weight: Theme.typography.weightMedium
        }
    ]
}
