pragma ComponentBehavior: Bound

import QtQuick 2.15
import QtQuick.Layouts 1.15

import Logos.Theme
import Logos.Controls
import Logos.Layouts
import Logos.Wallet

// The app's bar, the wallet control at its end, over the tabs.
// Use currentIndex to read the active tab; tabChanged(index) fires on selection.
Item {
    id: root

    property int currentIndex: 0

    // Wallet wiring, passed down from Main.qml.
    property var backend: null
    property var accountModel: null

    // Address of the account currently selected in the header control.
    readonly property string selectedAddress: accountControl.selectedAddress

    signal tabChanged(int index)

    implicitHeight: column.implicitHeight

    // Set from outside (a test, or Main) as well as by the bar.
    onCurrentIndexChanged: if (tabBar.currentIndex !== root.currentIndex) tabBar.currentIndex = root.currentIndex

    ColumnLayout {
        id: column

        anchors.fill: parent
        spacing: 0

        LogosPageBar {
            id: pageBar

            Layout.fillWidth: true
            title: qsTr("Logos Token")
            actions: [
                WalletControl {
                    id: accountControl
                    objectName: "tokenWalletControl"
                    compact: pageBar.phone
                    wallet: root.backend
                    accountModel: root.accountModel
                    viewportWidth: root.width
                    watchCall: function(result, success, failure) {
                        logos.watch(result, success, failure)
                    }
                }
            ]
        }

        LogosTabBar {
            id: tabBar

            Layout.fillWidth: true
            currentIndex: 0

            // TabBar sets its own currentIndex on a click.
            onCurrentIndexChanged: {
                if (root.currentIndex === tabBar.currentIndex)
                    return
                root.currentIndex = tabBar.currentIndex
                root.tabChanged(tabBar.currentIndex)
            }

            LogosTabButton {
                objectName: "tokenCreateTab"
                text: qsTr("Create")
                Accessible.name: qsTr("Open %1").arg(text)
            }

            LogosTabButton {
                objectName: "tokenInspectTab"
                text: qsTr("Inspect")
                Accessible.name: qsTr("Open %1").arg(text)
            }
        }
    }
}
