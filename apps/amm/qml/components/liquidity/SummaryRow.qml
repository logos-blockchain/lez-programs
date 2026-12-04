import QtQuick 2.15
import QtQuick.Layouts 1.15

import Logos.Theme
import Logos.Controls
import Logos.Layouts

// A label and its value on one line, the value under the label where the line
// is short.
LogosItemLayout {
    id: root

    property string label: ""
    property string value: ""
    property bool valueWrapAnywhere: false
    property bool estimated: false
    property string estimateHelp: qsTr("This value is derived from your LP token balance, total LP supply, and current pool reserves.")
    property color valueColor: Theme.palette.text
    property alias valueObjectName: valueText.objectName

    spacing: Theme.spacing.small

    LogosText {
        text: root.label
        color: Theme.palette.textSecondary
        font.pixelSize: Theme.typography.secondaryText
        elide: Text.ElideRight
    }

    meta: [
        LogosText {
            id: valueText

            Layout.fillWidth: true
            Layout.preferredWidth: implicitWidth
            text: root.value
            color: root.valueColor
            font.pixelSize: Theme.typography.secondaryText
            font.weight: Theme.typography.weightBold
            horizontalAlignment: Text.AlignRight
            wrapMode: root.valueWrapAnywhere ? Text.WrapAtWordBoundaryOrAnywhere : Text.Wrap
        },
        EstimateInfoButton {
            visible: root.estimated
            helpText: root.estimateHelp
        }
    ]
}
