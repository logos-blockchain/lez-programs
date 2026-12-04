pragma ComponentBehavior: Bound

import QtQuick 2.15
import QtQuick.Controls 2.15
import QtQuick.Layouts 1.15
import Logos.Theme
import Logos.Controls
import Logos.Wallet
import "../components/liquidity"
import "../components/shared"
import "../components/swap"

Item {
    id: root

    // Real backend replica (logos.module("amm_ui")), wired from Main.qml.
    property var backend: null

    // Current registry token snapshot from AmmUiBackend::tokenList() (local,
    // remote or cache — see apps/amm/README.md). Empty until the backend is
    // ready and the call resolves, or when no tokens are available.
    property var tokens: []

    // The wallet's token holdings (backend.tokenHoldings()), fed to the swap card's
    // account selectors. Refetched when the wallet opens (it needs an open wallet).
    property var holdings: []

    // Monotonic tag for refreshHoldings() requests: a callback applies only if it is still the
    // latest, so an out-of-order tokenHoldings reply can't clobber the current wallet's list.
    property int holdingsGeneration: 0

    // A pair handed over from the pool detail view. Held until tokenList() has
    // resolved, since the handoff can arrive before the config tokens do.
    property var pendingPair: null

    // Preselects a pool's pair on the swap card. Called by Main.qml when the pool
    // detail view's "Swap" button is pressed.
    function selectPair(pool) {
        if (!pool)
            return
        root.pendingPair = pool
        root.applyPendingPair()
    }

    // The pool config and the token config carry the same definition ids, so that
    // is the primary match; the symbol is a fallback for a config that only
    // agrees on the pair's names.
    function tokenFor(definitionId, symbol) {
        var i
        if (definitionId.length > 0) {
            for (i = 0; i < root.tokens.length; ++i) {
                if (String(root.tokens[i].definitionId) === definitionId)
                    return root.tokens[i]
            }
        }
        if (symbol.length > 0) {
            for (i = 0; i < root.tokens.length; ++i) {
                if (String(root.tokens[i].symbol) === symbol)
                    return root.tokens[i]
            }
        }
        return null
    }

    function applyPendingPair() {
        if (!root.pendingPair || root.tokens.length === 0)
            return
        var pair = root.pendingPair
        // One attempt per handoff: a pair the token config doesn't carry stays
        // unselected rather than lying in wait for a later tokenList() refresh.
        root.pendingPair = null
        var sell = root.tokenFor(String(pair.tokenADefinitionId || ""), String(pair.tokenA || ""))
        var buy = root.tokenFor(String(pair.tokenBDefinitionId || ""), String(pair.tokenB || ""))
        if (!sell && !buy)
            return
        swapCard.resetAmounts()
        if (sell)
            swapCard.setToken("sell", sell)
        if (buy)
            swapCard.setToken("buy", buy)
    }

    onTokensChanged: root.applyPendingPair()

    function refreshHoldings() {
        if (!root.backend)
            return
        // onBackendChanged and onIsWalletOpenChanged can start overlapping tokenHoldings
        // requests (a wallet-open refresh racing a just-closed one, or a fast wallet switch)
        // whose replies may arrive out of order. Tag each request and drop any callback a newer
        // request has superseded, so a stale (empty, or previous-wallet) list can't overwrite
        // the current holdings.
        const generation = ++root.holdingsGeneration
        logos.watch(root.backend.tokenHoldings(),
            function(list) {
                if (generation === root.holdingsGeneration)
                    root.holdings = list
            },
            function(err) {
                if (generation === root.holdingsGeneration)
                    console.warn("tokenHoldings error:", err)
            })
    }

    function loadTokens() {
        if (!root.backend)
            return
        logos.watch(root.backend.tokenList(),
            function(list) { root.tokens = list },
            function(err) { console.warn("tokenList error:", err) })
    }

    onBackendChanged: {
        if (root.backend) {
            root.loadTokens()
            root.refreshHoldings()
        }
    }

    Connections {
        target: root.backend
        function onIsWalletOpenChanged() { root.refreshHoldings() }
        // Re-fetch when the registry snapshot refreshes (e.g. a remote list lands).
        function onRegistryRevisionChanged() { root.loadTokens() }
        function onSyncStatusChanged() {
            if (root.backend && root.backend.syncStatus === "ready")
                root.refreshHoldings()
        }
    }

    AmmTheme { id: pageTheme }

    Rectangle {
        anchors.fill: parent
        color: pageTheme.colors.background

        // The card, centred while it fits the page; a taller one scrolls.
        Flickable {
            id: scroll

            readonly property real margin: Theme.pageMargin(width)

            anchors.fill: parent
            clip: true
            contentWidth: width
            contentHeight: Math.max(height, swapColumn.implicitHeight + 2 * margin)
            boundsBehavior: Flickable.StopAtBounds

            ScrollBar.vertical: LogosScrollBar {}

            ColumnLayout {
                id: swapColumn

                x: scroll.margin
                y: Math.max(scroll.margin, (scroll.height - implicitHeight) / 2)
                width: scroll.width - 2 * scroll.margin
                spacing: Theme.spacing.xlarge

                SwapCard {
                    id: swapCard
                    objectName: "swapCard"
                    Layout.alignment: Qt.AlignHCenter
                    Layout.fillWidth: true
                    Layout.maximumWidth: implicitWidth
                    theme: pageTheme
                    tokens: root.tokens
                    holdings: root.holdings
                    backend: root.backend

                    onRequestTokenSelect: function(side) {
                        tokenModal.targetSide = side
                        tokenModal.open()
                    }

                    onSubmitRequested: function(snapshot) {
                        swapConfirmationDialog.openWithSnapshot(snapshot)
                    }

                    onSwapSucceeded: function(result) {
                        swapToast.show(qsTr("Swap submitted"),
                                       qsTr("tx %1").arg(result.txHash))
                    }

                    onSwapFailed: function(message) {
                        console.warn("Swap failed:", message)
                    }
                }

                LogosText {
                    Layout.fillWidth: true
                    // Static copy: the only markup is the app's own.
                    text: qsTr("Buy and sell crypto on <b>LEZ</b>.")
                    textFormat: Text.StyledText
                    color: pageTheme.colors.textSecondary
                    font.pixelSize: Theme.typography.primaryText
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                }
            }
        }

        TokenSelectorModal {
            id: tokenModal
            objectName: "tokenSelectorModal"
            z: 10
            theme: pageTheme
            tokens: root.tokens

            property string targetSide: "sell"

            onTokenSelected: function(tok) {
                // Prevent picking the same token on both sides (a same-token pool
                // panics amm_core). The consolidated modal no longer takes a
                // disabled id, so enforce it at selection time.
                var other = targetSide === "sell" ? swapCard.buyToken : swapCard.sellToken
                if (other && tok
                        && String(tok.definitionId || "") === String(other.definitionId || "")) {
                    tokenModal.close()
                    return
                }
                swapCard.setToken(targetSide, tok)
                tokenModal.close()
            }
        }

        LogosToast {
            id: swapToast

            z: 30
            severity: LogosNotice.Success
            duration: 3600
            width: Math.max(0, Math.min(380, parent.width - 2 * Theme.pageMargin(parent.width)))

            anchors {
                bottom: parent.bottom
                bottomMargin: Theme.spacing.xlarge
                horizontalCenter: parent.horizontalCenter
            }
        }

        Component {
            id: swapConfirmationSummary

            SwapConfirmationSummary {
                theme: pageTheme
            }
        }

        TransactionConfirmationDialog {
            id: swapConfirmationDialog
            objectName: "swapConfirmDialog"
            title: qsTr("Confirm swap")
            confirmText: qsTr("Confirm swap")
            summary: swapConfirmationSummary

            onConfirmed: function(snapshot) {
                swapCard.executeSwap(snapshot)
            }
        }
    }
}
