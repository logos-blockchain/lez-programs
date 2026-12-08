pragma ComponentBehavior: Bound

import QtQuick 2.15
import QtQuick.Layouts 1.15

import Logos.Controls
import Logos.Layouts
import Logos.Wallet

// The app's header over its tabs. Use currentIndex to read the active tab;
// tabChanged(index) fires on selection. A tab carrying `items` opens a menu
// instead of switching directly, and the chosen entry lands in currentSubIndex
// (always 0 for tabs without a menu).
ColumnLayout {
    id: root

    property int currentIndex: 0
    property int currentSubIndex: 0

    readonly property var tabs: [
        { "label": qsTr("Trade"), "items": [] },
        { "label": qsTr("Explore"), "items": [] },
        { "label": qsTr("Pool"), "items": [qsTr("View positions"), qsTr("Create pool")] }
    ]

    // Wallet wiring, passed down from Main.qml.
    property var backend: null
    property var accountModel: null

    // Address of the account currently selected in the header control.
    readonly property string selectedAddress: accountControl.selectedAddress

    signal tabChanged(int index)
    signal settingsRequested()

    function select(index, subIndex) {
        root.currentIndex = index
        root.currentSubIndex = subIndex
        tabBar.currentIndex = index
        root.tabChanged(index)
    }

    spacing: 0

    LogosPageBar {
        id: pageBar

        Layout.fillWidth: true
        title: qsTr("Logos AMM")
        actions: [
            WalletControl {
                id: accountControl
                compact: pageBar.phone
                wallet: root.backend
                accountModel: root.accountModel
                viewportWidth: root.width
                watchCall: function(result, success, failure) {
                    logos.watch(result, success, failure)
                }
            }
        ]
        menu: LogosMenu {
            LogosMenuItem {
                objectName: "appSettingsMenuItem"
                text: qsTr("Settings…")
                onTriggered: root.settingsRequested()
            }
        }
    }

    LogosTabBar {
        id: tabBar

        Layout.fillWidth: true
        Accessible.name: qsTr("Primary navigation")

        // A click checks its tab before it clicks: the tab it switched to, so the
        // click doesn't switch again.
        property int switchedTo: -1

        // The arrow keys check a tab without clicking it: show its page, or open
        // its menu.
        onCurrentIndexChanged: {
            const index = tabBar.currentIndex
            if (index < 0 || index === root.currentIndex)
                return
            if ((root.tabs[index].items || []).length === 0) {
                root.select(index, 0)
                tabBar.switchedTo = index
                Qt.callLater(() => { tabBar.switchedTo = -1 })
            } else {
                Qt.callLater(() => tabBar.itemAt(index).openMenu())
            }
        }

        Repeater {
            model: root.tabs

            delegate: LogosTabButton {
                id: tabButton

                required property int index
                required property var modelData

                readonly property var items: modelData.items || []
                readonly property alias menu: tabMenu

                objectName: "navTab%1".arg(index)
                text: modelData.label

                Keys.onReturnPressed: tabButton.clicked()
                Keys.onEnterPressed: tabButton.clicked()

                // A tab with a menu moves only once an entry is chosen.
                function openMenu() {
                    tabBar.currentIndex = root.currentIndex
                    tabMenu.popupUnder(tabButton)
                }

                // The bar has already moved to this tab.
                onClicked: {
                    if (tabButton.items.length > 0)
                        tabButton.openMenu()
                    else if (tabBar.switchedTo !== tabButton.index)
                        root.select(tabButton.index, 0)
                }

                LogosMenu {
                    id: tabMenu

                    objectName: "navTabMenu%1".arg(tabButton.index)

                    Instantiator {
                        model: tabButton.items

                        delegate: LogosMenuItem {
                            required property int index
                            required property string modelData

                            objectName: "navMenuItem%1_%2".arg(tabButton.index).arg(index)
                            text: modelData
                            onTriggered: root.select(tabButton.index, index)
                        }

                        onObjectAdded: function(index, object) { tabMenu.insertItem(index, object) }
                        onObjectRemoved: function(index, object) { tabMenu.removeItem(object) }
                    }
                }
            }
        }
    }
}
