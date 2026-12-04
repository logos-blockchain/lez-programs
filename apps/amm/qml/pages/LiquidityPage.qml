import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQml

import Logos.Theme

import Logos.Controls
import Logos.Icons
import Logos.Wallet

import "../components/liquidity"
import "../state"

Item {
    id: root

    objectName: "liquidityPage"

    property var backend: null
    property var runtime: null
    readonly property NewPositionFlow flow: newPositionFlow

    // Wallet token holdings (backend.tokenHoldings()) feeding the create-pool
    // account selectors; refetched when the wallet opens.
    property var holdings: []

    // The liquidity token selector rows (backend.resolveTokens()): the app-owned union of
    // configured tokens and persisted-custom tokens. Refetched when the wallet opens/closes
    // (holdingId/balance change) and after a custom token is added.
    property var resolvedTokens: []
    property bool tokensLoading: false
    property int tokensGeneration: 0

    // A pair handed over from the pool detail view. Held until resolveTokens()
    // has answered, since the handoff can arrive before the selector's rows do.
    property var pendingPair: null

    // Clears the form back to a first-visit state. Called by Main.qml whenever the
    // page is navigated to, so a previous visit's pair and amounts don't linger.
    // A pair handed over by selectPair() is applied after this, not before.
    function resetForm() {
        root.pendingPair = null
        form.resetAll()
    }

    // Preselects a pool's pair on the new-position form. Called by Main.qml when
    // the pool detail view's "Add liquidity" button is pressed.
    function selectPair(pool) {
        if (!pool)
            return
        root.pendingPair = pool
        root.applyPendingPair()
    }

    // Only an id the selector actually offers can be preselected: the form drops
    // any selection that isn't in resolveTokens(), and the pool config could
    // carry a different id encoding than the resolved rows.
    function selectableTokenId(definitionId) {
        if (definitionId.length === 0)
            return ""
        for (var i = 0; i < root.resolvedTokens.length; ++i) {
            if (String(root.resolvedTokens[i].definitionId) === definitionId)
                return definitionId
        }
        return ""
    }

    function applyPendingPair() {
        // Guard on the list itself, not on tokensLoading: refreshTokens() assigns
        // resolvedTokens before it clears the flag, so this runs from
        // onResolvedTokensChanged while the load is still nominally in progress.
        if (!root.pendingPair || root.resolvedTokens.length === 0)
            return
        var pair = root.pendingPair
        // One attempt per handoff — see SwapPage.applyPendingPair().
        root.pendingPair = null
        var idA = root.selectableTokenId(String(pair.tokenADefinitionId || ""))
        var idB = root.selectableTokenId(String(pair.tokenBDefinitionId || ""))
        if (idA.length > 0)
            form.selectToken("A", idA)
        if (idB.length > 0)
            form.selectToken("B", idB)
    }

    onResolvedTokensChanged: root.applyPendingPair()

    function refreshHoldings() {
        if (!root.backend || root.runtime === null)
            return
        root.runtime.watch(root.backend.tokenHoldings(),
            function(list) { root.holdings = list },
            function(err) { console.warn("tokenHoldings error:", err) })
    }

    function refreshTokens() {
        if (!root.backend || root.runtime === null)
            return
        // Tag each request; a wallet toggle can start overlapping resolveTokens calls whose
        // replies arrive out of order — drop any superseded callback (mirrors SwapPage's
        // holdings-generation guard).
        const generation = ++root.tokensGeneration
        root.tokensLoading = true
        root.runtime.watch(root.backend.resolveTokens(),
            function(list) {
                if (generation !== root.tokensGeneration)
                    return
                root.resolvedTokens = list
                root.tokensLoading = false
            },
            function(err) {
                if (generation !== root.tokensGeneration)
                    return
                root.tokensLoading = false
                console.warn("resolveTokens error:", err)
            })
    }

    // Validates + persists a user-pasted custom token id, then refreshes the list and hands the
    // resolved row back to the form to complete selection (or reports the failure).
    function addCustomToken(tokenId) {
        if (!root.backend || root.runtime === null) {
            form.failTokenResolution("backend_error")
            return
        }
        root.runtime.watch(root.backend.addCustomToken(tokenId),
            function(result) {
                if (result && result.ok === true) {
                    root.refreshTokens()
                    form.finishTokenResolution(result.token)
                } else {
                    form.failTokenResolution(result && result.error ? result.error : "unresolved")
                }
            },
            function(err) {
                console.warn("addCustomToken error:", err)
                form.failTokenResolution("backend_error")
            })
    }

onBackendChanged: { root.refreshHoldings(); root.refreshTokens() }
    onRuntimeChanged: { root.refreshHoldings(); root.refreshTokens() }
    Component.onCompleted: { root.refreshHoldings(); root.refreshTokens() }

    Connections {
        target: root.backend
        function onIsWalletOpenChanged() { root.refreshHoldings(); root.refreshTokens() }
        // Re-fetch when the registry snapshot refreshes (e.g. a remote list lands).
        function onRegistryRevisionChanged() { root.refreshTokens() }
        function onSyncStatusChanged() {
            if (root.backend && root.backend.syncStatus === "ready") {
                root.refreshHoldings()
                root.refreshTokens()
            }
        }
    }

    readonly property int pageMargin: Theme.pageMargin(width)
    readonly property int contentMaxWidth: 1200
    readonly property bool wideLayout: width >= 760
    readonly property int stepRailWidth: Math.max(210, Math.min(330,
                                                                  (width - pageMargin * 2) * 0.30))

    AmmTheme {
        id: theme
    }

    NewPositionFlow {
        id: newPositionFlow

        backend: root.backend
        runtime: root.runtime
        active: root.visible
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
        contentHeight: Math.max(height, pageLayout.y + pageLayout.implicitHeight + root.pageMargin)
        enabled: !confirmationDialog.opened
        flickableDirection: Flickable.VerticalFlick
        boundsBehavior: Flickable.StopAtBounds

        ScrollBar.vertical: LogosScrollBar {}

        ColumnLayout {
            id: pageLayout

            x: Math.max(root.pageMargin, (scroll.width - width) / 2)
            y: root.pageMargin
            width: Math.max(0, Math.min(root.contentMaxWidth,
                                        scroll.width - root.pageMargin * 2))
            spacing: Theme.spacing.xlarge

            RowLayout {
                Layout.fillWidth: true
                spacing: Theme.spacing.large

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: Theme.spacing.tiny

                    LogosText {
                        Layout.fillWidth: true
                        text: qsTr("New position")
                        color: theme.colors.textPrimary
                        font.pixelSize: Theme.typography.pageTitleText
                        font.weight: Theme.typography.weightBold
                        font.letterSpacing: 0
                        wrapMode: Text.Wrap
                    }

                    LogosText {
                        Layout.fillWidth: true
                        text: form.contextStatusText()
                        color: theme.colors.textSecondary
                        font.pixelSize: Theme.typography.secondaryText
                        elide: Text.ElideRight
                    }
                }

                LogosIconButton {
                    objectName: "refreshPositionButton"
                    iconSource: LogosIcons.refresh
                    iconColor: theme.colors.textSecondary
                    iconSize: Theme.size.iconMedium
                    enabled: !root.tokensLoading && !newPositionFlow.submitting
                    Accessible.name: qsTr("Refresh position data")
                    ToolTip.visible: hovered
                    ToolTip.text: Accessible.name
                    onClicked: { root.refreshTokens(); root.refreshHoldings() }
                }
            }

            Rectangle {
                id: compactSteps

                objectName: "compactPositionSteps"
                Layout.fillWidth: true
                implicitHeight: compactStepRow.implicitHeight + 2 * Theme.spacing.large
                visible: !root.wideLayout
                radius: Theme.spacing.radiusXlarge
                color: theme.colors.cardBg
                border.color: theme.colors.border
                border.width: Theme.size.borderWidth

                RowLayout {
                    id: compactStepRow

                    anchors.fill: parent
                    anchors.margins: Theme.spacing.large
                    spacing: Theme.spacing.medium

                    StepMarker {
                        Layout.fillWidth: active
                        colors: theme.colors
                        stepNumber: 1
                        label: qsTr("Select pair and fees")
                        active: !form.hasPair
                        complete: form.hasPair
                        showLabel: active
                    }

                    Rectangle {
                        Layout.preferredWidth: Theme.spacing.xlarge
                        Layout.preferredHeight: Theme.size.borderWidth
                        color: form.hasPair ? theme.colors.ctaBg : theme.colors.divider
                    }

                    StepMarker {
                        Layout.fillWidth: active
                        colors: theme.colors
                        stepNumber: 2
                        label: form.missingPool
                               ? qsTr("Set price and deposit")
                               : qsTr("Enter deposit amounts")
                        active: form.hasPair
                        showLabel: active
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.alignment: Qt.AlignTop
                spacing: root.wideLayout ? Theme.spacing.xxlarge : 0

                Rectangle {
                    id: positionStepRail

                    objectName: "positionStepRail"
                    Layout.preferredWidth: root.stepRailWidth
                    Layout.alignment: Qt.AlignTop
                    implicitHeight: verticalSteps.implicitHeight + 2 * Theme.spacing.xlarge
                    visible: root.wideLayout
                    radius: Theme.spacing.radiusXlarge
                    color: theme.colors.cardBg
                    border.color: theme.colors.border
                    border.width: Theme.size.borderWidth

                    ColumnLayout {
                        id: verticalSteps

                        anchors.fill: parent
                        anchors.margins: Theme.spacing.xlarge
                        spacing: 0

                        StepMarker {
                            Layout.fillWidth: true
                            colors: theme.colors
                            stepNumber: 1
                            label: qsTr("Select token pair and fees")
                            active: !form.hasPair
                            complete: form.hasPair
                        }

                        Rectangle {
                            Layout.leftMargin: Theme.spacing.large
                            Layout.preferredWidth: Theme.size.borderWidth
                            Layout.preferredHeight: Theme.spacing.xlarge
                            color: form.hasPair ? theme.colors.ctaBg : theme.colors.divider
                        }

                        StepMarker {
                            Layout.fillWidth: true
                            colors: theme.colors
                            stepNumber: 2
                            label: form.missingPool
                                   ? qsTr("Set price and deposit amounts")
                                   : qsTr("Enter deposit amounts")
                            active: form.hasPair
                        }
                    }
                }

                NewPositionForm {
                    id: form

                    objectName: "newPositionForm"
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignTop
                    theme: theme
                    headingText: form.hasPair ? qsTr("Deposit tokens") : qsTr("Select pair")
                    headingDetail: form.hasPair
                                   ? qsTr("Specify the token amounts for your liquidity contribution.")
                                   : qsTr("Choose two tokens for this position.")
                    showRefreshAction: false
                    holdings: root.holdings
                    tokens: root.resolvedTokens
                    loadingTokens: root.tokensLoading
                    walletReady: newPositionFlow.walletStateReady
                                 && root.backend !== null
                                 && root.backend.isWalletOpen
                    flowState: newPositionFlow.viewState

                    onQuoteRequested: function(immediate, quoteRequest) {
                        newPositionFlow.scheduleQuote(immediate, quoteRequest)
                    }

                    onConfirmationRequested: function(snapshot) {
                        confirmationDialog.openWithSnapshot(snapshot)
                    }

                    onTokenResolveRequested: function(tokenId) {
                        root.addCustomToken(tokenId)
                    }

                    onDraftChanged: newPositionFlow.draftChanged()
                    onPairReset: newPositionFlow.resetPoolExistence()
                    onRefreshRequested: { root.refreshTokens(); root.refreshHoldings() }
                }
            }
        }
    }

    Connections {
        target: newPositionFlow

        // Token resolution now goes app-side (addCustomToken → form callbacks); the flow only
        // signals when a pool-existence change should re-request the quote.
        function onQuoteRefreshRequested(immediate) {
            form.requestQuote(immediate)
        }
    }

    Component {
        id: liquidityConfirmationSummary

        LiquidityConfirmationSummary { }
    }

    TransactionConfirmationDialog {
        id: confirmationDialog

        objectName: "liquidityConfirmDialog"
        title: qsTr("Confirm new position")
        confirmText: qsTr("Submit")
        busy: newPositionFlow.submitting
        summary: liquidityConfirmationSummary

        onConfirmed: function(snapshot) {
            newPositionFlow.confirm(snapshot)
        }
    }

    component StepMarker: RowLayout {
        id: marker

        required property var colors
        required property int stepNumber
        required property string label
        property bool active: false
        property bool complete: false
        property bool showLabel: true

        spacing: Theme.spacing.medium

        Rectangle {
            Layout.preferredWidth: Theme.size.controlMedium
            Layout.preferredHeight: Theme.size.controlMedium
            radius: Theme.spacing.radiusXlarge
            color: marker.active
                   ? marker.colors.ctaBg
                   : marker.complete ? marker.colors.selection : marker.colors.inputBg
            border.color: marker.active || marker.complete
                          ? marker.colors.ctaBg : marker.colors.borderStrong
            border.width: Theme.size.borderWidth
            Accessible.ignored: true

            LogosText {
                anchors.centerIn: parent
                text: marker.stepNumber
                color: marker.active
                       ? marker.colors.background
                       : marker.complete ? marker.colors.ctaBg : marker.colors.textPlaceholder
                font.pixelSize: Theme.typography.primaryText
                font.weight: Theme.typography.weightBold
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            visible: marker.showLabel
            spacing: Theme.spacing.tiny

            LogosText {
                Layout.fillWidth: true
                text: qsTr("Step %1").arg(marker.stepNumber)
                color: marker.active || marker.complete
                       ? marker.colors.textSecondary : marker.colors.textPlaceholder
                font.pixelSize: Theme.typography.secondaryText
                elide: Text.ElideRight
            }

            LogosText {
                Layout.fillWidth: true
                text: marker.label
                color: marker.active || marker.complete
                       ? marker.colors.textPrimary : marker.colors.textSecondary
                font.pixelSize: Theme.typography.primaryText
                font.weight: marker.active ? Theme.typography.weightBold : Theme.typography.weightRegular
                wrapMode: Text.Wrap
            }
        }
    }
}
