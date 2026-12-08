pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

import Logos.Theme
import Logos.Controls

import "../components/liquidity"
import "../components/shared"

Item {
    id: root

    // Real backend replica (logos.module("amm_ui")) and the watch runtime,
    // wired from Main.qml. Null until the app is ready.
    property var backend: null
    property var runtime: null

    // Emitted when a row is activated (click or keyboard); Main.qml opens the
    // pool detail view with the row's pool object.
    signal poolActivated(var pool)

    readonly property int pageMargin: Theme.pageMargin(width)
    readonly property int contentMaxWidth: 760
    readonly property int poolCount: root.pools ? root.pools.length : 0
    readonly property bool showEmptyState: root.poolCount === 0

    // Known pools from AmmUiBackend::poolList()'s current registry snapshot
    // (local, remote or cache). Each entry is rendered generically, so adding
    // pairs needs no change here. Empty until the backend is ready and the call
    // resolves, or when no pools are available.
    property var pools: []

    // The swap fee is instance-wide (AmmConfig.swapFeeBps), not per pool, so it is read once
    // from the config and applied to every row. -1 until loaded / if the config is unavailable.
    property int swapFeeBps: -1

    function loadPools() {
        if (!root.backend || !root.runtime)
            return
        root.runtime.watch(root.backend.poolList(),
            function(list) { root.pools = list },
            function(err) { console.warn("poolList error:", err) })
    }

    function loadSwapFee() {
        if (!root.backend || !root.runtime)
            return
        root.runtime.watch(root.backend.configAccount(),
            function(res) {
                root.swapFeeBps = (res && res.status === "ok" && res.swapFeeBps !== undefined)
                                  ? Number(res.swapFeeBps) : -1
            },
            function(err) { console.warn("configAccount error:", err) })
    }

    onBackendChanged: { root.loadPools(); root.loadSwapFee() }
    onRuntimeChanged: { root.loadPools(); root.loadSwapFee() }

    Connections {
        target: root.backend
        // Re-fetch when the registry snapshot refreshes (e.g. a remote list lands).
        function onRegistryRevisionChanged() { root.loadPools(); root.loadSwapFee() }
    }

    AmmTheme {
        id: theme
    }

    function feeLabel(feeBps) {
        if (feeBps === undefined || feeBps === null || Number(feeBps) < 0)
            return qsTr("—")
        var percentage = Number(feeBps) / 100
        return qsTr("%1%").arg(percentage.toLocaleString(Qt.locale(), "f", 2))
    }

    Rectangle {
        anchors.fill: parent
        color: theme.colors.background
    }

    Flickable {
        id: scroll

        anchors.fill: parent
        clip: true
        contentWidth: width
        contentHeight: Math.max(height, pageContent.y + pageContent.implicitHeight
                                + root.pageMargin)
        flickableDirection: Flickable.VerticalFlick
        boundsBehavior: Flickable.StopAtBounds

        ScrollBar.vertical: LogosScrollBar {}

        Item {
            id: pageContent

            x: Math.max(root.pageMargin, (scroll.width - width) / 2)
            y: root.pageMargin
            width: Math.max(0, Math.min(root.contentMaxWidth,
                                        scroll.width - root.pageMargin * 2))
            implicitHeight: contentColumn.implicitHeight

            Column {
                id: contentColumn

                width: parent.width
                spacing: Theme.spacing.xlarge

                Column {
                    width: parent.width
                    spacing: Theme.spacing.small

                    LogosText {
                        text: qsTr("Pools")
                        color: theme.colors.textPrimary
                        font.pixelSize: Theme.typography.pageTitleText
                        font.weight: Theme.typography.weightBold
                    }

                    LogosText {
                        text: qsTr("Pools")
                        color: theme.colors.textSecondary
                        font.pixelSize: Theme.typography.primaryText
                    }
                }

                Rectangle {
                    id: poolsList

                    objectName: "poolsList"
                    width: parent.width
                    implicitHeight: !root.showEmptyState
                                    ? listContent.implicitHeight : 144
                    color: theme.colors.cardBg
                    radius: Theme.spacing.radiusXlarge
                    border.color: theme.colors.border
                    border.width: Theme.size.borderWidth

                    Column {
                        id: listContent

                        width: parent.width
                        visible: !root.showEmptyState

                        Item {
                            width: parent.width
                            height: Theme.size.touchTarget

                            LogosText {
                                anchors.left: parent.left
                                anchors.leftMargin: Theme.spacing.xlarge
                                anchors.verticalCenter: parent.verticalCenter
                                text: qsTr("Pair")
                                color: theme.colors.textSecondary
                                font.pixelSize: Theme.typography.secondaryText
                                font.weight: Theme.typography.weightBold
                            }

                            LogosText {
                                anchors.right: parent.right
                                anchors.rightMargin: Theme.spacing.xlarge
                                anchors.verticalCenter: parent.verticalCenter
                                text: qsTr("Fee")
                                color: theme.colors.textSecondary
                                font.pixelSize: Theme.typography.secondaryText
                                font.weight: Theme.typography.weightBold
                            }
                        }

                        Rectangle {
                            width: parent.width
                            height: Theme.size.borderWidth
                            color: theme.colors.divider
                        }

                        Repeater {
                            model: root.pools || []

                            delegate: PoolRow {
                                width: listContent.width
                                showDivider: index < root.poolCount - 1
                                objectName: "poolRow%1".arg(index)
                            }
                        }

                        // Keeps the last row's hover tint off the card's rounded
                        // bottom corners, which a square child would paint over.
                        Item {
                            width: parent.width
                            height: Theme.spacing.small
                        }
                    }

                    LogosText {
                        id: emptyState

                        objectName: "poolsListEmptyState"
                        anchors.centerIn: parent
                        width: parent.width - 40
                        visible: root.showEmptyState
                        text: qsTr("No pools configured.")
                        color: theme.colors.textSecondary
                        font.pixelSize: Theme.typography.primaryText
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.Wrap
                    }
                }
            }
        }
    }

    component PoolRow: Item {
        id: row

        required property var modelData
        required property int index
        property bool showDivider: false
        readonly property var pool: modelData
        readonly property string pairText: qsTr("%1 / %2")
                                           .arg(String(pool.tokenA || ""))
                                           .arg(String(pool.tokenB || ""))
        readonly property string feeText: root.feeLabel(root.swapFeeBps)

        height: Math.max(Theme.size.touchTarget, Theme.size.controlXLarge + 2 * Theme.spacing.medium)
        activeFocusOnTab: true

        Accessible.role: Accessible.Button
        Accessible.name: qsTr("%1, %2 fee").arg(row.pairText).arg(row.feeText)
        Accessible.onPressAction: row.activate()

        function activate() {
            root.poolActivated(row.pool)
        }

        Keys.onReturnPressed: row.activate()
        Keys.onEnterPressed: row.activate()
        Keys.onSpacePressed: row.activate()

        // Hover/focus tint sits behind the content so the row reads as clickable.
        Rectangle {
            anchors.fill: parent
            color: theme.colors.panelHoverBg
            opacity: rowMouse.containsMouse || row.activeFocus ? 1 : 0
            visible: opacity > 0

            Behavior on opacity {
                NumberAnimation { duration: 120 }
            }
        }

        MouseArea {
            id: rowMouse

            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: row.activate()
        }

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: Theme.spacing.xlarge
            anchors.rightMargin: Theme.spacing.xlarge
            spacing: Theme.spacing.medium

            TokenPairAvatars {
                theme: theme
                symbolA: String(row.pool.tokenA || "")
                symbolB: String(row.pool.tokenB || "")
            }

            LogosText {
                Layout.fillWidth: true
                text: row.pairText
                color: theme.colors.textPrimary
                font.pixelSize: Theme.typography.subtitleText
                font.weight: Theme.typography.weightMedium
                elide: Text.ElideRight
            }

            LogosBadge {
                text: row.feeText
                color: theme.colors.textPrimary
            }
        }

        Rectangle {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            visible: row.showDivider
            height: Theme.size.borderWidth
            color: theme.colors.divider
        }
    }
}
