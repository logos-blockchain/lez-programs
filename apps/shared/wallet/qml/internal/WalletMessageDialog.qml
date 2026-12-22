import QtQuick
import QtQuick.Controls

import Logos.Theme
import Logos.Controls

// A wallet error, in the dialog's message.
LogosDialog {
    id: root

    parent: Overlay.overlay
    title: qsTr("Wallet error")
    preferredWidth: 380
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside

    onOpened: closeButton.forceActiveFocus()

    rightActions: [
        LogosButton {
            id: closeButton
            text: qsTr("Close")
            onClicked: root.close()
        }
    ]
}
