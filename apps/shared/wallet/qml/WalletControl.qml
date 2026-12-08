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
    property var accountModel: null
    property var watchCall: null
    property bool compact: false
    property real viewportWidth: width
    property int selectedIndex: 0
    property bool busy: false
    property bool waitingForWallet: false
    property bool submittingWalletPassword: false
    property bool cancellationRequested: false

    readonly property bool connected: root.wallet !== null && root.wallet.isWalletOpen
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
    // Shorter labels, set by the host where its bar is narrow.
    readonly property bool compactLayout: root.compact
    readonly property string selectedAddress: root.accountAt(root.selectedIndex, "address")
    readonly property string selectedName: root.accountAt(root.selectedIndex, "name")
    readonly property string selectedBalance: root.accountAt(root.selectedIndex, "balance")
    readonly property bool selectedIsPublic: root.accountAt(root.selectedIndex, "isPublic") === true
    // The account paying transaction fees, chosen by the backend (LEZ charges public
    // transactions). Empty when no public account is funded.
    readonly property string feePayerId: root.wallet && root.wallet.feePayerId
                                         ? String(root.wallet.feePayerId).toLowerCase() : ""
    // Bumped whenever the account rows change, so bindings over them re-evaluate.
    property int accountsRevision: 0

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
            required property string name
            required property string balance
            required property bool isPublic
            required property bool canPayFees
        }
        onCountChanged: root.clampSelection()
        onObjectAdded: root.accountsRevision++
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
        const entry = index >= 0 && index < accounts.count ? accounts.objectAt(index) : null
        return entry ? entry[field] : (field === "isPublic" ? false : "")
    }

    function clampSelection() {
        if (accounts.count === 0) {
            root.selectedIndex = 0
        } else {
            root.selectedIndex = Math.max(0, Math.min(root.selectedIndex, accounts.count - 1))
        }
    }

    function shortAddress(address) {
        return address && address.length > 13
            ? address.substring(0, 6) + "..." + address.substring(address.length - 4)
            : address || ""
    }

    function watchResult(result, success, failure) {
        if (root.watchCall) {
            root.watchCall(result, success, failure)
        } else {
            success(result)
        }
    }

    function showError(message) {
        messageDialog.message = message
        messageDialog.open()
    }

    // Tries without a password first, even after a wrong one: another app may have opened the
    // shared wallet since. The password prompt follows only if the wallet is still locked.
    function openWallet() {
        if (!root.wallet || root.busy)
            return
        root.submitOpenWallet()
    }

    function submitOpenWallet(password) {
        root.busy = true
        root.waitingForWallet = true
        root.cancellationRequested = false
        root.submittingWalletPassword = password !== undefined
        try {
            const call = root.submittingWalletPassword
                ? root.wallet.openExistingWithPassword(password) : root.wallet.openExisting()
            root.watchResult(call, function(ok) {
                if (!ok) {
                    root.waitingForWallet = false
                    root.busy = false
                    root.showError(qsTr("Wallet could not be opened."))
                }
            }, function(error) {
                root.waitingForWallet = false
                root.busy = false
                root.showError(qsTr("Wallet could not be opened: %1").arg(error))
            })
        } catch (error) {
            root.waitingForWallet = false
            root.busy = false
            root.showError(qsTr("Wallet could not be opened: %1").arg(error))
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
        function onModelReset() { root.clampSelection(); root.accountsRevision++ }
        function onRowsInserted() { root.clampSelection(); root.accountsRevision++ }
        function onRowsRemoved() { root.clampSelection(); root.accountsRevision++ }
        function onDataChanged() { root.accountsRevision++ }
    }

    Connections {
        target: root.wallet
        ignoreUnknownSignals: true

        function onSyncStatusChanged() {
            if (!root.wallet)
                return
            if (root.wallet.syncStatus !== "closed")
                unlockWalletDialog.close()  // the wallet opened, or is opening, without it
            if (root.wallet.syncStatus === "ready") {
                root.waitingForWallet = false
                root.busy = false
                root.cancellationRequested = false
            } else if (root.wallet.syncStatus === "error"
                       || root.wallet.syncStatus === "closed") {
                const wasWaiting = root.waitingForWallet
                root.waitingForWallet = false
                root.busy = false
                if (wasWaiting || root.cancellationRequested) {
                    root.cancellationRequested = false
                    if (!(createWalletDialog.opened
                          && createWalletDialog.mnemonic.length > 0)) {
                        if (root.wallet.syncError === "wrong_password") {
                            if (root.submittingWalletPassword)
                                root.showError(qsTr("Incorrect wallet password. Try again."))
                            else if (root.wallet.openExistingWithPassword)
                                unlockWalletDialog.open()
                        } else
                            root.showError(root.wallet.syncError
                                ? qsTr("Wallet synchronization failed: %1").arg(root.wallet.syncError)
                                : qsTr("Wallet could not be opened."))
                    }
                }
            }
        }
    }

    onConnectedChanged: {
        if (!root.connected) {
            root.selectedIndex = 0
            walletMenu.close()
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

        onClicked: {
            root.waitingForWallet = false
            root.busy = false
            root.cancellationRequested = true
            if (root.wallet)
                root.wallet.cancelSync ? root.wallet.cancelSync() : root.wallet.disconnectWallet()
        }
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
        text: root.busy ? qsTr("Connecting...") : qsTr("Connect")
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
        implicitWidth: implicitContentWidth + leftPadding + rightPadding
        leftPadding: Theme.spacing.medium
        rightPadding: Theme.spacing.medium
        Accessible.name: qsTr("Wallet account %1").arg(root.selectedAddress)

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
                color: Theme.palette.success
            }

            LogosText {
                id: accountButtonLabel
                Layout.fillWidth: true
                text: root.shortAddress(root.selectedAddress) || qsTr("Connected")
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
                    width: overview.width
                    spacing: Theme.spacing.medium

                    RowLayout {
                        Layout.fillWidth: true

                        Item { Layout.fillWidth: true }

                        WalletIconButton {
                            objectName: "walletAccountsButton"
                            iconSource: Qt.resolvedUrl("icons/account.svg")
                            accessibleName: qsTr("Accounts")
                            onClicked: walletStack.push(accountList)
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
                                        text: root.selectedName || qsTr("Account")
                                        color: Theme.palette.text
                                        font.weight: Theme.typography.weightBold
                                        elide: Text.ElideRight
                                    }

                                    LogosBadge {
                                        text: root.selectedIsPublic ? qsTr("Public") : qsTr("Private")
                                        color: Theme.palette.textSecondary
                                    }

                                    Item { Layout.fillWidth: true }
                                }

                                meta: LogosText {
                                    Layout.preferredWidth: implicitWidth
                                    text: root.selectedBalance || "-"
                                    color: Theme.palette.text
                                    font.weight: Theme.typography.weightBold
                                }
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Theme.spacing.tiny

                                LogosText {
                                    Layout.fillWidth: true
                                    text: root.selectedAddress
                                    color: Theme.palette.textSecondary
                                    font.family: Theme.typography.mono
                                    font.pixelSize: Theme.typography.secondaryText
                                    elide: Text.ElideMiddle
                                }

                                LogosCopyButton {
                                    visible: root.selectedAddress.length > 0
                                    value: root.selectedAddress
                                    Accessible.name: qsTr("Copy address")
                                }
                            }
                        }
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
                        required property int index
                        required property string name
                        required property string address
                        required property string balance
                        required property bool isPublic
                        required property bool canPayFees
                        readonly property bool eligible: payerRow.canPayFees

                        width: ListView.view.width
                        height: payerRow.eligible ? payerDelegate.implicitHeight + 6 : 0
                        visible: payerRow.eligible

                        AccountDelegate {
                            id: payerDelegate
                            width: parent.width
                            index: payerRow.index
                            name: payerRow.name
                            address: payerRow.address
                            balance: payerRow.balance
                            isPublic: payerRow.isPublic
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
                        iconSource: Qt.resolvedUrl("icons/back.svg")
                        accessibleName: qsTr("Back")
                        onClicked: walletStack.pop()
                    }

                    LogosText {
                        Layout.fillWidth: true
                        text: qsTr("Accounts")
                        color: Theme.palette.text
                        font.weight: Theme.typography.weightBold
                    }
                }

                ListView {
                    id: accountListView
                    objectName: "walletAccountList"
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.minimumHeight: 0
                    Layout.preferredHeight: Math.min(contentHeight, 260)
                    clip: true
                    spacing: Theme.spacing.small
                    model: root.accountModel
                    ScrollBar.vertical: LogosScrollBar { }

                    delegate: AccountDelegate {
                        width: ListView.view.width
                        highlighted: index === root.selectedIndex
                        onClicked: {
                            root.selectedIndex = index
                            walletStack.pop()
                        }
                    }
                }

                LogosButton {
                    objectName: "walletAddAccountButton"
                    Layout.fillWidth: true
                    text: qsTr("Add account")
                    enabled: !root.busy
                    onClicked: createAccountDialog.open()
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
            root.submitOpenWallet(password)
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
            root.busy = true
            try {
                root.watchResult(root.wallet.createNewDefault(password), function(mnemonic) {
                    root.busy = false
                    if (mnemonic && mnemonic.length > 0)
                        createWalletDialog.mnemonic = mnemonic
                    else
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
        onCancelSyncRequested: {
            root.waitingForWallet = false
            root.busy = false
            root.cancellationRequested = true
            if (root.wallet)
                root.wallet.cancelSync ? root.wallet.cancelSync() : root.wallet.disconnectWallet()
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
                const request = isPublic
                    ? root.wallet.createAccountPublic()
                    : root.wallet.createAccountPrivate()
                root.watchResult(request, function(accountId) {
                    root.busy = false
                    if (accountId && accountId.length > 0) {
                        createAccountDialog.close()
                    } else {
                        root.showError(qsTr("Account could not be created."))
                    }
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
