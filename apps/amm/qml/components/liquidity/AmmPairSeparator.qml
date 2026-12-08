import QtQuick

import Logos.Theme
import Logos.Icons
import Logos.Controls

// A divider with a button on it that swaps the pair's two sides.
Item {
    id: root

    required property var theme
    property string accessibleName: qsTr("Swap token order")

    signal clicked

    implicitHeight: button.height

    Rectangle {
        anchors.verticalCenter: parent.verticalCenter
        anchors.left: parent.left
        anchors.right: parent.right
        height: Theme.size.borderWidth
        color: root.theme.colors.divider
    }

    // The arrow points down: a right arrow turned.
    LogosIconButton {
        id: button

        anchors.centerIn: parent
        rotation: 90
        enabled: root.enabled
        iconSource: LogosIcons.arrowRight
        Accessible.name: root.accessibleName
        onClicked: root.clicked()
    }
}
