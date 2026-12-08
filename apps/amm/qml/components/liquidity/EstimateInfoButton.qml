import QtQuick 2.15

import Logos.Controls

// Explains why a value is an estimate.
LogosInfoButton {
    id: root

    property string helpText: qsTr("This value is derived from your LP token balance, total LP supply, and current pool reserves.")

    title: qsTr("Estimated value")
    text: root.helpText
    Accessible.name: qsTr("Why this value is an estimate")
}
