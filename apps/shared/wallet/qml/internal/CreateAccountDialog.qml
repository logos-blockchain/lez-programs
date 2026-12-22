import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

import Logos.Theme
import Logos.Controls
import Logos.Layouts

LogosDialog {
    id: root

    property bool busy: false

    signal createRequested(bool isPublic)

    parent: Overlay.overlay
    title: qsTr("Create account")
    preferredWidth: 380
    closePolicy: root.busy ? Popup.NoAutoClose : Popup.CloseOnEscape | Popup.CloseOnPressOutside

    onAboutToShow: privateSwitch.checked = false
    onOpened: privateSwitch.forceActiveFocus()

    body: LogosItemLayout {
        ColumnLayout {
            spacing: Theme.spacing.tiny

            LogosText {
                Layout.fillWidth: true
                text: privateSwitch.checked ? qsTr("Private") : qsTr("Public")
                font.weight: Theme.typography.weightBold
            }

            LogosText {
                Layout.fillWidth: true
                text: privateSwitch.checked
                    ? qsTr("Private balance and activity")
                    : qsTr("Public balance and activity")
                color: Theme.palette.textSecondary
                wrapMode: Text.WordWrap
            }
        }

        trailing: LogosSwitch {
            id: privateSwitch
            objectName: "privateAccountSwitch"
            Accessible.name: qsTr("Create private account")
            enabled: !root.busy
        }
    }

    leftActions: [
        LogosButton {
            text: qsTr("Cancel")
            enabled: !root.busy
            onClicked: root.close()
        }
    ]

    rightActions: [
        LogosButton {
            id: createButton
            objectName: "createAccountButton"
            variant: LogosButton.Variant.Primary
            text: root.busy ? qsTr("Creating...") : qsTr("Create")
            enabled: !root.busy
            onClicked: root.createRequested(!privateSwitch.checked)
        }
    ]
}
