pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

import Logos.Theme
import Logos.Icons
import Logos.Controls
import Logos.Layouts

Item {
    id: root

    property var wallet: null
    property var portfolio: null
    property var network: null
    property var accountModel: null
    property var watchCall: null
    property bool compact: false
    property real viewportWidth: width
    property int selectedIndex: -1
    property bool busy: false
    property bool waitingForWallet: false
    property bool submittingWalletPassword: false
    property bool cancellationRequested: false

    readonly property bool synchronizing: root.wallet !== null
        && root.wallet.initialSync === true
        && (root.wallet.syncStatus === "opening" || root.wallet.syncStatus === "syncing")
    readonly property bool syncFailed: root.wallet !== null
        && root.wallet.syncStatus === "error"
    readonly property bool syncProgressKnown: root.wallet !== null
        && root.wallet.syncProgressKnown === true
    readonly property string syncProgressText: {
        if (!root.synchronizing)
            return ""
        if (root.syncProgressKnown && root.wallet.syncTargetBlock > 0) {
            return qsTr("Syncing wallet · %1 / %2 · %3 blocks left")
                .arg(root.wallet.syncCurrentBlock)
                .arg(root.wallet.syncTargetBlock)
                .arg(root.wallet.syncRemainingBlocks)
        }
        return qsTr("Synchronizing wallet…")
    }
    property bool openPending: false
    property bool advancedExpanded: false
    property bool availableExpanded: false
    property string postCreationWarning: ""
    property bool createdWalletAwaitingAcknowledgement: false

    readonly property bool connected: root.wallet !== null && root.wallet.isWalletOpen
    readonly property string syncStatus: root.wallet
                                         ? String(root.wallet.syncStatus || "closed")
                                         : "closed"
    readonly property bool compactLayout: root.compact
    readonly property bool walletOpening: root.wallet !== null
        && (root.wallet.syncStatus === "opening"
            || root.wallet.syncStatus === "syncing")
    readonly property string selectedAddress: root.accountAt(root.selectedIndex, "address")
    readonly property string selectedDisplayAddress: root.accountAt(root.selectedIndex, "displayAddress")
    readonly property string selectedBalance: root.accountAt(root.selectedIndex, "balance")
    readonly property string selectedName: root.accountAt(root.selectedIndex, "name")
    readonly property bool selectedIsPublic: root.accountAt(root.selectedIndex, "isPublic") === true
    // The account paying transaction fees, chosen by the backend (LEZ charges public
    // transactions). Empty when no public account is funded.
    readonly property string feePayerId: root.wallet && root.wallet.feePayerId
                                         ? String(root.wallet.feePayerId).toLowerCase() : ""
    // Bumped whenever the account rows change, so bindings over them re-evaluate.
    property int accountsRevision: 0
    readonly property var portfolioProvider: root.portfolio ? root.portfolio : root.wallet
    readonly property var networkProvider: root.network ? root.network : root.wallet
    readonly property string activeNetwork: root.networkProvider
        && root.networkProvider.walletNetwork !== undefined
        ? root.networkProvider.walletNetwork
        : root.networkProvider && root.networkProvider.activeNetwork
            ? root.networkProvider.activeNetwork : ""
    readonly property string networkStatus: root.networkProvider
        && root.networkProvider.networkStatus !== undefined
        ? root.networkProvider.networkStatus : ""
    readonly property string assetStatus: root.portfolioProvider
        && root.portfolioProvider.assetStatus !== undefined
        ? root.portfolioProvider.assetStatus : ""
    readonly property string assetError: root.portfolioProvider && root.portfolioProvider.assetError
        ? root.portfolioProvider.assetError : ""
    readonly property var walletAssets: root.portfolioProvider && root.portfolioProvider.assets
        ? root.portfolioProvider.assets : []
    readonly property var heldAssets: root.walletAssets.filter(asset => asset.section === "assets")
    readonly property var availableAssets: root.walletAssets.filter(asset => asset.section === "available")
    readonly property string primaryName: root.wallet && root.wallet.primaryAccountName
        ? root.wallet.primaryAccountName : root.selectedName

    implicitWidth: root.synchronizing
        ? cancelSyncButton.implicitWidth
        : root.syncFailed ? syncErrorButton.implicitWidth
        : root.connected ? connectedButton.implicitWidth : connectButton.implicitWidth
    implicitHeight: Theme.touch ? Theme.size.touchTarget : Theme.size.controlLarge

    Instantiator {
        id: accounts
        model: root.accountModel
        delegate: QtObject {
            required property string address
            required property string displayAddress
            required property string name
            required property bool isPublic
            required property bool canPayFees
            required property string balance
            required property bool isPrimary
            required property bool canBePrimary
            required property string kind
        }
        onCountChanged: root.syncPrimarySelection()
        onObjectAdded: { root.accountsRevision++; Qt.callLater(root.syncPrimarySelection) }
        onObjectRemoved: root.accountsRevision++
    }

    function feePayerBalance() {
        for (let i = 0; i < accounts.count; ++i) {
            const entry = accounts.objectAt(i)
            if (entry && entry.address.toLowerCase() === root.feePayerId)
                return entry.balance
        }
        return ""
    }

    function fundedAccountCount() {
        let count = 0
        for (let i = 0; i < accounts.count; ++i) {
            const entry = accounts.objectAt(i)
            if (entry && entry.canPayFees)
                ++count
        }
        return count
    }

    function chooseFeePayer(address) {
        if (!root.wallet || !root.wallet.setFeePayer || root.busy)
            return
        try {
            root.watchResult(root.wallet.setFeePayer(address), function(ok) {
                if (ok)
                    walletStack.pop()
                else
                    root.showError(qsTr("This account cannot pay fees."))
            }, function(error) {
                root.showError(qsTr("Fee payer could not be changed: %1").arg(error))
            })
        } catch (error) {
            root.showError(qsTr("Fee payer could not be changed: %1").arg(error))
        }
    }

    function accountAt(index, field) {
        root.accountsRevision
        const entry = index >= 0 && index < accounts.count ? accounts.objectAt(index) : null
        return entry ? entry[field] : (field === "isPublic" ? false : "")
    }

    function syncPrimarySelection() {
        const requested = root.wallet && root.wallet.primaryAccountAddress
        let firstEligible = -1
        for (let index = 0; root.connected && index < accounts.count; ++index) {
            const account = accounts.objectAt(index)
            if (!account || !account.canBePrimary)
                continue
            if (requested ? account.address === requested : account.isPrimary) {
                root.selectedIndex = index
                return
            }
            if (firstEligible < 0 && account.kind === "user")
                firstEligible = index
        }
        root.selectedIndex = firstEligible
    }

    function shortAddress(address) {
        return address && address.length > 13
            ? address.substring(0, 6) + "…" + address.substring(address.length - 4)
            : address || ""
    }

    function watchResult(result, success, failure) {
        if (root.watchCall)
            root.watchCall(result, success, failure)
        else
            success(result)
    }

    function showError(message) {
        messageDialog.message = message
        messageDialog.open()
    }

    function walletRefreshWarning(subject) {
        if (!root.wallet || root.wallet.syncStatus !== "error")
            return ""
        return qsTr("%1 was created, but could not be refreshed. Reconnect the wallet to refresh it.")
            .arg(subject)
    }

    function finishOpen() {
        root.waitingForWallet = false
        root.openPending = false
        root.busy = false
    }

    function failOpen(message) {
        if (!root.openPending)
            return
        root.finishOpen()
        root.showError(message)
    }

    // The replica delivers the status and its reason separately. Read both once
    // the signals settle and never treat an accepted call as a completed open.
    function showOpenFailure() {
        if (!root.wallet || root.connected || createWalletDialog.opened)
            return
        const error = root.wallet.syncError
        if (root.syncStatus === "closed" && error === "wrong_password") {
            if (root.submittingWalletPassword)
                root.showError(qsTr("Incorrect wallet password. Try again."))
            else
                unlockWalletDialog.open()
        } else if (root.syncStatus === "error" || root.syncStatus === "closed") {
            root.showError(error ? qsTr("Wallet could not be opened: %1").arg(error)
                                 : qsTr("Wallet could not be opened."))
        }
    }

    function cancelSync() {
        root.finishOpen()
        root.cancellationRequested = true
        if (root.wallet)
            root.wallet.cancelSync ? root.wallet.cancelSync() : root.wallet.disconnectWallet()
    }

    // Another app may already have unlocked the shared wallet.
    function openWallet(password) {
        if (!root.wallet || root.busy || root.walletOpening)
            return
        root.busy = true
        root.waitingForWallet = true
        root.cancellationRequested = false
        root.openPending = true
        root.submittingWalletPassword = password !== undefined
        try {
            const call = root.submittingWalletPassword
                ? root.wallet.openExistingWithPassword(password) : root.wallet.openExisting()
            root.watchResult(call, function(ok) {
                if (!ok)
                    root.failOpen(qsTr("Wallet could not be opened."))
            }, function(error) {
                root.failOpen(qsTr("Wallet could not be opened: %1").arg(error))
            })
        } catch (error) {
            root.failOpen(qsTr("Wallet could not be opened: %1").arg(error))
        }
    }

    function makePrimary(address) {
        if (!root.wallet || !address)
            return
        try {
            root.watchResult(root.wallet.setPrimaryAccount(address), function(ok) {
                if (!ok)
                    root.showError(qsTr("This account cannot be primary."))
                root.syncPrimarySelection()
            }, function(error) {
                root.showError(qsTr("Primary account could not be changed: %1").arg(error))
            })
        } catch (error) {
            root.showError(qsTr("Primary account could not be changed: %1").arg(error))
        }
    }

    function retryWalletSync() {
        if (!root.wallet || root.busy)
            return
        if (!root.connected) {
            root.openWallet()
            return
        }
        root.busy = true
        root.waitingForWallet = true
        root.cancellationRequested = false
        if (root.wallet.refreshAccounts)
            root.wallet.refreshAccounts()
    }

    TextEdit {
        id: clipboardProxy
        visible: false
    }

    function copyToClipboard(text) {
        if (!text)
            return
        clipboardProxy.text = text
        clipboardProxy.selectAll()
        clipboardProxy.copy()
        clipboardProxy.deselect()
        clipboardProxy.text = ""
    }

    Connections {
        target: root.accountModel
        ignoreUnknownSignals: true
        function onModelReset() { Qt.callLater(root.syncPrimarySelection) }
        function onRowsInserted() { Qt.callLater(root.syncPrimarySelection) }
        function onRowsRemoved() { Qt.callLater(root.syncPrimarySelection) }
        function onDataChanged() {
            root.accountsRevision++
            Qt.callLater(root.syncPrimarySelection)
        }
    }

    Connections {
        target: root.wallet
        ignoreUnknownSignals: true

        function onPrimaryAccountAddressChanged() { root.syncPrimarySelection() }

        function onSyncStatusChanged() {
            const status = root.wallet.syncStatus
            if (status !== "closed")
                unlockWalletDialog.close()
            if (status === "ready" || status === "error" || status === "closed") {
                if (status !== "ready" && (root.openPending || root.cancellationRequested))
                    Qt.callLater(root.showOpenFailure)
                if (root.waitingForWallet)
                    root.finishOpen()
                root.cancellationRequested = false
            }
        }
    }

    onConnectedChanged: {
        if (!root.connected) {
            root.selectedIndex = -1
            walletMenu.close()
            renameDialog.close()
        } else {
            root.syncPrimarySelection()
        }
    }

    onViewportWidthChanged: {
        if (walletMenu.opened)
            Qt.callLater(walletMenu.updateAnchor)
    }

    LogosButton {
        id: syncErrorButton
        objectName: "walletSyncErrorButton"
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        visible: root.syncFailed
        compact: true
        text: root.compactLayout ? qsTr("Retry") : qsTr("Retry wallet sync")
        leadingIcon.source: LogosIcons.warning
        leadingIcon.color: Theme.palette.error
        leadingIcon.size: Theme.size.iconSmall
        Accessible.name: qsTr("Retry wallet synchronization")
        ToolTip.text: root.wallet && root.wallet.syncError
            ? qsTr("Wallet synchronization failed: %1").arg(root.wallet.syncError)
            : Accessible.name
        ToolTip.visible: hovered

        onClicked: root.retryWalletSync()
    }

    LogosButton {
        id: cancelSyncButton
        objectName: "walletCancelSyncButton"
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        visible: root.synchronizing
        compact: true
        variant: LogosButton.Variant.Primary
        implicitWidth: root.compactLayout ? implicitContentWidth + leftPadding + rightPadding : 220
        // Narrow, the strip along the bottom shows the progress.
        text: root.compactLayout ? qsTr("Cancel sync") : root.syncProgressText
        Accessible.name: qsTr("Cancel wallet synchronization")
        Accessible.description: root.syncProgressText

        Rectangle {
            anchors.left: parent.left
            anchors.bottom: parent.bottom
            anchors.leftMargin: Theme.spacing.small
            anchors.bottomMargin: Theme.spacing.tiny
            z: 1
            width: root.syncProgressKnown && root.wallet.syncTargetBlock > 0
                ? (parent.width - 2 * Theme.spacing.small)
                  * Math.min(1, root.wallet.syncCurrentBlock / root.wallet.syncTargetBlock)
                : 0
            height: Theme.size.focusWidth
            radius: height / 2
            color: Theme.palette.primarySoft
            visible: root.syncProgressKnown
        }

        onClicked: root.cancelSync()
    }

    LogosButton {
        id: connectButton
        objectName: "walletConnectButton"
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        visible: !root.connected && !root.synchronizing && !root.syncFailed
        enabled: root.wallet !== null && !root.busy
        compact: true
        variant: LogosButton.Variant.Primary
        text: root.busy || root.walletOpening ? qsTr("Connecting...") : qsTr("Connect")
        Accessible.name: qsTr("Connect wallet")

        onClicked: {
            if (root.wallet && root.wallet.walletExists)
                root.openWallet()
            else
                createWalletDialog.open()
        }
    }

    Button {
        id: connectedButton
        objectName: "walletAccountButton"
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        visible: root.connected && !root.synchronizing && !root.syncFailed
        enabled: !root.busy && !root.synchronizing
        implicitHeight: Theme.touch ? Theme.size.touchTarget : Theme.size.controlLarge
        implicitWidth: Math.min(root.compactLayout ? 138 : 220, implicitContentWidth + leftPadding + rightPadding)
        leftPadding: Theme.spacing.medium
        rightPadding: Theme.spacing.medium
        Accessible.name: qsTr("Wallet account %1").arg(root.primaryName || root.selectedDisplayAddress)

        background: Rectangle {
            color: connectedButton.pressed ? Theme.palette.border : Theme.palette.backgroundTertiary
            border.width: walletMenu.opened || connectedButton.activeFocus ? Theme.size.borderWidth : 0
            border.color: Theme.palette.primary
            radius: Theme.spacing.radiusMedium
        }

        contentItem: RowLayout {
            spacing: Theme.spacing.small

            Rectangle {
                Layout.preferredWidth: Theme.spacing.small
                Layout.preferredHeight: Theme.spacing.small
                radius: width / 2
                objectName: "walletNetworkStatusIndicator"
                color: !root.networkStatus || root.networkStatus === "ready"
                    ? Theme.palette.success
                    : root.networkStatus === "loading" ? Theme.palette.warning : Theme.palette.error
            }

            LogosText {
                id: accountButtonLabel
                Layout.fillWidth: true
                text: root.primaryName || root.shortAddress(root.selectedDisplayAddress) || qsTr("Connected")
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Theme.palette.text
                horizontalAlignment: Text.AlignHCenter
            }

            LogosIcon {
                visible: !root.compactLayout
                Layout.preferredWidth: Theme.size.iconXSmall
                Layout.preferredHeight: Theme.size.iconXSmall
                source: walletMenu.opened ? LogosIcons.triangleUp : LogosIcons.triangleDown
                color: Theme.palette.textSecondary
            }
        }

        onClicked: {
            if (walletMenu.opened || Date.now() - walletMenu.lastClosedMs < 200)
                walletMenu.close()
            else
                walletMenu.open()
        }
    }

    component AssetCard: Rectangle {
        id: assetCard

        required property var modelData
        readonly property string tokenId: modelData.displayDefinitionId || modelData.definitionId
        readonly property string balanceText: modelData.status === "ready"
            ? modelData.balance : qsTr("Unavailable")
        Layout.fillWidth: true
        implicitHeight: assetRow.implicitHeight + 2 * Theme.spacing.medium
        color: Theme.palette.backgroundTertiary
        radius: Theme.spacing.radiusMedium
        border.width: Theme.size.borderWidth
        border.color: Theme.palette.border
        Accessible.name: qsTr("%1 token, balance %2").arg(modelData.name).arg(balanceText)

        RowLayout {
            id: assetRow
            anchors.fill: parent
            anchors.margins: Theme.spacing.medium
            spacing: Theme.spacing.small

            ColumnLayout {
                Layout.fillWidth: true
                spacing: Theme.spacing.tiny

                LogosText {
                    Layout.fillWidth: true
                    text: assetCard.modelData.name
                    textFormat: Text.PlainText
                    font.weight: Theme.typography.weightBold
                    elide: Text.ElideRight
                }

                LogosText {
                    Layout.fillWidth: true
                    text: root.shortAddress(assetCard.tokenId)
                    color: Theme.palette.textSecondary
                    font.family: Theme.typography.mono
                    font.pixelSize: Theme.typography.secondaryText
                    elide: Text.ElideMiddle
                }
            }

            LogosText {
                objectName: "walletAssetBalance"
                Layout.maximumWidth: assetRow.width / 2
                text: assetCard.balanceText
                font.family: Theme.typography.mono
                wrapMode: Text.WrapAnywhere
            }

            LogosCopyButton {
                value: assetCard.tokenId
                Accessible.name: qsTr("Copy token ID")
            }
        }
    }

    Popup {
        id: walletMenu
        objectName: "walletMenu"
        property real lastClosedMs: 0
        property point anchorPosition: Qt.point(0, 0)
        readonly property var viewport: Overlay.overlay
        readonly property real spaceAbove: Math.max(0, anchorPosition.y - 20)
        readonly property real spaceBelow: viewport
            ? Math.max(0, viewport.height - anchorPosition.y - connectedButton.height - 20)
            : implicitHeight
        readonly property bool opensAbove: spaceBelow < implicitHeight && spaceAbove > spaceBelow
        readonly property real availableMenuHeight: opensAbove ? spaceAbove : spaceBelow
        parent: connectedButton
        x: viewport
            ? Math.max(12 - anchorPosition.x,
                       Math.min(connectedButton.width - width,
                                viewport.width - width - 12 - anchorPosition.x))
            : connectedButton.width - width
        y: opensAbove
            ? -height - 8
            : connectedButton.height + 8
        width: Math.min(360, Math.max(0, Math.min(root.viewportWidth,
                                                  viewport ? viewport.width : root.viewportWidth) - 24))
        height: Math.min(implicitHeight, availableMenuHeight)
        margins: Theme.spacing.medium
        padding: Theme.spacing.medium
        focus: true
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside

        function updateAnchor() {
            if (viewport)
                anchorPosition = connectedButton.mapToItem(viewport, 0, 0)
        }

        onAboutToShow: updateAnchor()

        onClosed: {
            walletMenu.lastClosedMs = Date.now()
            if (walletStack.depth > 1)
                walletStack.pop(null, StackView.Immediate)
        }

        Connections {
            target: walletMenu.opened ? walletMenu.viewport : null

            function onWidthChanged() { Qt.callLater(walletMenu.updateAnchor) }
            function onHeightChanged() { Qt.callLater(walletMenu.updateAnchor) }
        }

        background: Rectangle {
            color: Theme.palette.backgroundSecondary
            border.color: Theme.palette.border
            border.width: Theme.size.borderWidth
            radius: Theme.spacing.radiusLarge
        }

        contentItem: StackView {
            id: walletStack
            objectName: "walletStack"
            clip: true
            width: walletMenu.availableWidth
            height: walletMenu.availableHeight
            implicitWidth: walletMenu.availableWidth
            implicitHeight: currentItem ? currentItem.implicitHeight : 0
            initialItem: walletOverview
        }

        Component {
            id: walletOverview

            // Scrolls when the window is too short for every card.
            Flickable {
                id: overview
                objectName: "walletOverview"
                implicitHeight: overviewColumn.implicitHeight
                contentWidth: width
                contentHeight: overviewColumn.implicitHeight
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: LogosScrollBar { }

                ColumnLayout {
                    id: overviewColumn
                    objectName: "walletOverviewContent"
                    width: overview.width
                    spacing: Theme.spacing.medium

                    RowLayout {
                        Layout.fillWidth: true

                        LogosText {
                            objectName: "walletNetworkName"
                            Layout.fillWidth: true
                            text: root.activeNetwork || qsTr("Wallet")
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            color: Theme.palette.textSecondary
                        }

                        WalletIconButton {
                            objectName: "walletAccountsButton"
                            iconSource: Qt.resolvedUrl("icons/account.svg")
                            accessibleName: qsTr("Accounts")
                            onClicked: walletStack.push(accountList, StackView.Immediate)
                        }

                        WalletIconButton {
                            objectName: "walletDisconnectButton"
                            iconSource: Qt.resolvedUrl("icons/power.svg")
                            accessibleName: qsTr("Disconnect")
                            onClicked: {
                                walletMenu.close()
                                if (root.wallet)
                                    root.wallet.disconnectWallet()
                            }
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: accountCard.implicitHeight + 24
                        color: Theme.palette.backgroundTertiary
                        radius: Theme.spacing.radiusMedium

                        ColumnLayout {
                            id: accountCard
                            anchors.fill: parent
                            anchors.margins: Theme.spacing.medium
                            spacing: Theme.spacing.small

                            LogosItemLayout {
                                Layout.fillWidth: true
                                spacing: Theme.spacing.small

                                RowLayout {
                                    spacing: Theme.spacing.small

                                    LogosText {
                                        Layout.fillWidth: true
                                        Layout.maximumWidth: implicitWidth
                                        text: root.primaryName || qsTr("No primary account")
                                        textFormat: Text.PlainText
                                        color: Theme.palette.text
                                        font.weight: Theme.typography.weightBold
                                        elide: Text.ElideRight
                                    }

                                    LogosBadge {
                                        objectName: "walletPrimaryAccountType"
                                        visible: root.selectedIndex >= 0
                                        text: root.selectedIsPublic ? qsTr("Public") : qsTr("Private")
                                        color: Theme.palette.textSecondary
                                    }

                                    Item { Layout.fillWidth: true }
                                }

                                meta: LogosText {
                                    Layout.maximumWidth: accountCard.width / 3
                                    visible: root.selectedBalance.length > 0
                                    elide: Text.ElideRight
                                    text: root.selectedBalance
                                    color: Theme.palette.text
                                    font.weight: Theme.typography.weightBold
                                }
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Theme.spacing.tiny

                                LogosText {
                                    Layout.fillWidth: true
                                    text: root.selectedDisplayAddress
                                    color: Theme.palette.textSecondary
                                    font.family: Theme.typography.mono
                                    font.pixelSize: Theme.typography.secondaryText
                                    elide: Text.ElideMiddle
                                }

                                LogosCopyButton {
                                    objectName: "walletCopyAddressButton"
                                    visible: root.selectedDisplayAddress.length > 0
                                    value: root.selectedDisplayAddress
                                    Accessible.name: qsTr("Copy address")
                                }
                            }
                        }
                    }

                    LogosText {
                        visible: root.portfolioProvider !== null && root.portfolioProvider.assets !== undefined
                        text: qsTr("Assets")
                        font.weight: Theme.typography.weightBold
                    }

                    LogosText {
                        objectName: "walletAssetsLoadingLabel"
                        visible: root.assetStatus === "loading"
                        text: qsTr("Loading balances…")
                        color: Theme.palette.textSecondary
                    }

                    LogosText {
                        Layout.fillWidth: true
                        visible: root.assetError.length > 0
                            || (root.assetStatus === "ready" && root.walletAssets.length === 0)
                        text: root.assetError
                            ? qsTr("Some balances are unavailable (%1)").arg(root.assetError)
                            : qsTr("No assets yet")
                        textFormat: Text.PlainText
                        color: root.assetError ? Theme.palette.warning : Theme.palette.textSecondary
                        wrapMode: Text.Wrap
                    }

                    Repeater {
                        objectName: "walletAssetRepeater"
                        model: root.heldAssets
                        delegate: AssetCard { objectName: "walletAssetBox" }
                    }

                    LogosButton {
                        objectName: "walletAvailableAssetsButton"
                        Layout.fillWidth: true
                        compact: true
                        visible: root.availableAssets.length > 0
                        text: root.availableExpanded ? qsTr("Hide available tokens")
                                                     : qsTr("Available tokens")
                        onClicked: root.availableExpanded = !root.availableExpanded
                    }

                    Repeater {
                        objectName: "walletAvailableAssetRepeater"
                        model: root.availableExpanded ? root.availableAssets : []
                        delegate: AssetCard { objectName: "walletAvailableAssetBox" }
                    }

                    Rectangle {
                        objectName: "walletFeePayerCard"
                        Layout.fillWidth: true
                        implicitHeight: feePayerRow.implicitHeight + 24
                        color: Theme.palette.backgroundTertiary
                        radius: Theme.spacing.radiusMedium

                        RowLayout {
                            id: feePayerRow
                            anchors.fill: parent
                            anchors.margins: Theme.spacing.medium
                            spacing: Theme.spacing.small

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: Theme.spacing.tiny

                                LogosText {
                                    text: qsTr("Fee payer")
                                    color: Theme.palette.textSecondary
                                    font.pixelSize: Theme.typography.secondaryText
                                }

                                LogosText {
                                    objectName: "walletFeePayerLabel"
                                    Layout.fillWidth: true
                                    text: {
                                        root.accountsRevision
                                        if (!root.feePayerId)
                                            return qsTr("No funded public account")
                                        const balance = root.feePayerBalance()
                                        return balance
                                            ? qsTr("%1 · %2").arg(root.shortAddress(root.feePayerId)).arg(balance)
                                            : root.shortAddress(root.feePayerId)
                                    }
                                    color: root.feePayerId ? Theme.palette.text : Theme.palette.warning
                                    elide: Text.ElideRight
                                }
                            }

                            LogosButton {
                                objectName: "walletChangeFeePayerButton"
                                compact: true
                                text: qsTr("Change")
                                enabled: !root.busy
                                onClicked: walletStack.push(feePayerList)
                            }
                        }
                    }
                }
            }
        }

        Component {
            id: feePayerList

            ColumnLayout {
                spacing: Theme.spacing.medium

                RowLayout {
                    Layout.fillWidth: true

                    WalletIconButton {
                        iconSource: Qt.resolvedUrl("icons/back.svg")
                        accessibleName: qsTr("Back")
                        onClicked: walletStack.pop()
                    }

                    LogosText {
                        Layout.fillWidth: true
                        text: qsTr("Fee payer")
                        color: Theme.palette.text
                        font.weight: Theme.typography.weightBold
                    }
                }

                ListView {
                    objectName: "walletFeePayerList"
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.minimumHeight: 0
                    Layout.preferredHeight: Math.min(contentHeight, 260)
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    model: root.accountModel
                    ScrollBar.vertical: LogosScrollBar { }

                    // Scrolls with the payers, so short windows keep room for the list.
                    header: ColumnLayout {
                        width: ListView.view.width
                        spacing: Theme.spacing.medium

                        LogosText {
                            Layout.fillWidth: true
                            text: qsTr("Pays the network fee for every transaction this app submits.")
                            color: Theme.palette.textSecondary
                            font.pixelSize: Theme.typography.secondaryText
                            wrapMode: Text.WordWrap
                        }

                        LogosText {
                            objectName: "walletNoFeePayerLabel"
                            Layout.fillWidth: true
                            Layout.bottomMargin: Theme.spacing.small
                            visible: { root.accountsRevision; return root.fundedAccountCount() === 0 }
                            text: qsTr("No public account holds enough to pay transaction fees. Fund one to submit transactions.")
                            color: Theme.palette.warning
                            wrapMode: Text.WordWrap
                        }
                    }

                    // Private accounts and balances below the fee reserve cannot pay; they collapse to nothing.
                    delegate: Item {
                        id: payerRow
                        required property string name
                        required property string address
                        required property string balance
                        required property bool canPayFees
                        readonly property bool eligible: payerRow.canPayFees

                        width: ListView.view.width
                        height: payerRow.eligible ? payerDelegate.implicitHeight + 6 : 0
                        visible: payerRow.eligible

                        ItemDelegate {
                            id: payerDelegate
                            width: parent.width
                            text: qsTr("%1 · %2").arg(payerRow.name).arg(payerRow.balance)
                            contentItem: LogosText {
                                text: payerDelegate.text
                                textFormat: Text.PlainText
                                elide: Text.ElideRight
                                color: payerDelegate.highlighted ? Theme.palette.primary : Theme.palette.text
                            }
                            background: Rectangle {
                                color: payerDelegate.hovered || payerDelegate.highlighted
                                    ? Theme.palette.backgroundTertiary : Theme.palette.backgroundSecondary
                                radius: Theme.spacing.radiusMedium
                            }
                            highlighted: payerRow.address.toLowerCase() === root.feePayerId
                            onClicked: root.chooseFeePayer(payerRow.address)
                        }
                    }
                }
            }
        }

        Component {
            id: accountList
            ColumnLayout {
                spacing: Theme.spacing.medium
                RowLayout {
                    Layout.fillWidth: true
                    WalletIconButton {
                        objectName: "walletAccountsBackButton"
                        iconSource: Qt.resolvedUrl("icons/back.svg")
                        accessibleName: qsTr("Back")
                        onClicked: walletStack.pop(null, StackView.Immediate)
                    }
                    LogosText {
                        Layout.fillWidth: true
                        text: qsTr("Accounts")
                        color: Theme.palette.text
                        font.weight: Theme.typography.weightBold
                    }
                }
                LogosText {
                    Layout.fillWidth: true
                    visible: walletMenu.availableMenuHeight >= 280
                    text: qsTr("Choose the account used as your wallet identity. Program records stay under Advanced.")
                    color: Theme.palette.textSecondary
                    font.pixelSize: Theme.typography.secondaryText
                    wrapMode: Text.Wrap
                }
                ListView {
                    id: accountListView
                    objectName: "walletAccountList"
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.minimumHeight: 0
                    Layout.preferredHeight: Math.min(contentHeight, 300)
                    clip: true
                    spacing: 0
                    model: root.accountModel
                    ScrollBar.vertical: LogosScrollBar { }
                    delegate: Item {
                        id: accountWrapper
                        required property string balance
                        required property string name
                        required property string alias
                        required property string address
                        required property string displayAddress
                        required property string kind
                        required property string section
                        required property string programName
                        required property string accountType
                        required property string decodedData
                        required property string visibility
                        required property bool canBePrimary
                        required property bool isPrimary

                        readonly property bool shown: section === "accounts"
                            || (root.advancedExpanded && section === "advanced")
                        width: ListView.view.width
                        height: shown ? accountDelegate.implicitHeight + 6 : 0
                        visible: shown

                        AccountDelegate {
                            id: accountDelegate
                            width: parent.width
                            name: accountWrapper.name
                            balance: accountWrapper.balance
                            alias: accountWrapper.alias
                            address: accountWrapper.address
                            displayAddress: accountWrapper.displayAddress
                            kind: accountWrapper.kind
                            section: accountWrapper.section
                            programName: accountWrapper.programName
                            accountType: accountWrapper.accountType
                            decodedData: accountWrapper.decodedData
                            visibility: accountWrapper.visibility
                            canBePrimary: accountWrapper.canBePrimary
                            isPrimary: accountWrapper.isPrimary
                            onMakePrimaryRequested: function(address) { root.makePrimary(address) }
                            onRenameRequested: function(address, alias) {
                                renameDialog.accountAddress = address
                                renameField.text = alias
                                renameDialog.open()
                            }
                        }
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: Theme.spacing.small
                    LogosButton {
                        objectName: "walletAdvancedAccountsButton"
                        Layout.fillWidth: true
                        text: root.advancedExpanded ? qsTr("Hide advanced") : qsTr("Advanced")
                        compact: true
                        onClicked: root.advancedExpanded = !root.advancedExpanded
                    }
                    LogosButton {
                        objectName: "walletAddAccountButton"
                        Layout.fillWidth: true
                        compact: true
                        text: qsTr("Add account")
                        enabled: !root.busy
                        onClicked: createAccountDialog.open()
                    }
                }
            }
        }
    }

    LogosDialog {
        id: unlockWalletDialog
        objectName: "unlockWalletDialog"
        parent: Overlay.overlay
        title: qsTr("Unlock wallet")
        preferredWidth: 380
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        onOpened: unlockPassword.forceActiveFocus()
        onClosed: unlockPassword.text = ""

        function unlock() {
            const password = unlockPassword.text
            unlockWalletDialog.close()
            root.openWallet(password)
        }

        body: LogosFormField {
            label: qsTr("Wallet password")

            LogosTextField {
                id: unlockPassword
                objectName: "unlockWalletPasswordField"
                textInput.Accessible.name: unlockPassword.Accessible.name
                textInput.Accessible.description: unlockPassword.Accessible.description
                placeholderText: qsTr("Wallet password")
                echoMode: TextInput.Password
                Keys.onReturnPressed: unlockWalletDialog.unlock()
                Keys.onEnterPressed: unlockWalletDialog.unlock()
            }
        }

        leftActions: [
            LogosButton {
                text: qsTr("Cancel")
                onClicked: unlockWalletDialog.close()
            }
        ]

        rightActions: [
            LogosButton {
                objectName: "unlockWalletButton"
                variant: LogosButton.Variant.Primary
                text: qsTr("Unlock")
                onClicked: unlockWalletDialog.unlock()
            }
        ]
    }

    LogosDialog {
        id: renameDialog
        objectName: "walletRenameDialog"
        property string accountAddress: ""
        parent: Overlay.overlay
        preferredWidth: 360
        title: qsTr("Rename account")
        onOpened: renameField.forceActiveFocus()
        body: LogosTextField {
            id: renameField
            objectName: "walletAliasField"
            textInput.maximumLength: 40
            placeholderText: qsTr("Account name")
            textInput.Accessible.name: renameField.placeholderText
            Keys.onReturnPressed: renameDialog.accept()
        }
        leftActions: [
            LogosButton {
                text: qsTr("Cancel")
                onClicked: renameDialog.close()
            }
        ]
        rightActions: [
            LogosButton {
                objectName: "walletSaveAliasButton"
                text: qsTr("Save")
                variant: LogosButton.Variant.Primary
                onClicked: renameDialog.accept()
            }
        ]
        onAccepted: {
            if (!root.wallet)
                return
            try {
                root.watchResult(root.wallet.setAccountAlias(accountAddress, renameField.text),
                    function(ok) {
                        if (!ok)
                            root.showError(qsTr("Account name could not be saved."))
                    }, function(error) {
                        root.showError(qsTr("Account name could not be saved: %1").arg(error))
                    })
            } catch (error) {
                root.showError(qsTr("Account name could not be saved: %1").arg(error))
            }
        }
    }

    CreateWalletDialog {
        id: createWalletDialog
        objectName: "createWalletDialog"
        walletHome: root.wallet ? root.wallet.walletHome || "" : ""
        busy: root.busy
        syncing: root.synchronizing
        syncProgressKnown: root.syncProgressKnown
        syncCurrentBlock: root.wallet ? root.wallet.syncCurrentBlock || 0 : 0
        syncTargetBlock: root.wallet ? root.wallet.syncTargetBlock || 0 : 0
        syncRemainingBlocks: root.wallet ? root.wallet.syncRemainingBlocks || 0 : 0
        syncError: root.wallet ? root.wallet.syncError || "" : ""

        onCreateRequested: function(password) {
            if (!root.wallet || root.busy)
                return
            root.postCreationWarning = ""
            root.createdWalletAwaitingAcknowledgement = false
            root.busy = true
            try {
                root.watchResult(root.wallet.createNewDefault(password), function(mnemonic) {
                    root.busy = false
                    if (mnemonic && mnemonic.length > 0) {
                        createWalletDialog.mnemonic = mnemonic
                        root.createdWalletAwaitingAcknowledgement = true
                        root.postCreationWarning = root.walletRefreshWarning(qsTr("Wallet"))
                    } else
                        createWalletDialog.errorText = qsTr("Wallet could not be created.")
                }, function(error) {
                    root.busy = false
                    createWalletDialog.errorText = qsTr("Wallet could not be created: %1").arg(error)
                })
            } catch (error) {
                root.busy = false
                createWalletDialog.errorText = qsTr("Wallet could not be created: %1").arg(error)
            }
        }
        onCopyRequested: function(text) { root.copyToClipboard(text) }
        onCancelSyncRequested: root.cancelSync()
        onClosed: {
            const warning = root.postCreationWarning.length > 0 ? root.postCreationWarning
                : root.createdWalletAwaitingAcknowledgement
                    ? root.walletRefreshWarning(qsTr("Wallet")) : ""
            root.postCreationWarning = ""
            root.createdWalletAwaitingAcknowledgement = false
            if (warning.length > 0)
                root.showError(warning)
        }
    }

    CreateAccountDialog {
        id: createAccountDialog
        objectName: "createAccountDialog"
        busy: root.busy
        onCreateRequested: function(isPublic) {
            if (!root.wallet || root.busy)
                return
            root.busy = true
            try {
                const request = isPublic ? root.wallet.createAccountPublic()
                                         : root.wallet.createAccountPrivate()
                root.watchResult(request, function(accountId) {
                    root.busy = false
                    if (accountId && accountId.length > 0) {
                        createAccountDialog.close()
                        Qt.callLater(function() {
                            const warning = root.walletRefreshWarning(qsTr("Account"))
                            if (warning.length > 0)
                                root.showError(warning)
                        })
                    } else
                        root.showError(qsTr("Account could not be created."))
                }, function(error) {
                    root.busy = false
                    root.showError(qsTr("Account could not be created: %1").arg(error))
                })
            } catch (error) {
                root.busy = false
                root.showError(qsTr("Account could not be created: %1").arg(error))
            }
        }
    }

    WalletMessageDialog {
        id: messageDialog
        objectName: "walletMessageDialog"
    }
}
