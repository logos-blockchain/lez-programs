import QtQuick
import QtQuick.Layouts

import Logos.Theme
import Logos.Controls

ColumnLayout {
    id: root

    property var theme
    property var snapshot: ({})
    readonly property var intent: root.snapshot.intent || ({})

    // Exact output guarantees the received amount and caps the spent amount;
    // exact input is the reverse. The wording and which value is the bound flip
    // accordingly.
    readonly property bool isExactOut: (root.snapshot.swapMode || "") === "swap-exact-output"

    spacing: Theme.spacing.medium

    Rectangle {
        Layout.fillWidth: true
        color: root.theme.colors.inputBg
        radius: Theme.spacing.radiusLarge
        implicitHeight: payColumn.implicitHeight + 2 * Theme.spacing.medium

        ColumnLayout {
            id: payColumn
            anchors.fill: parent
            anchors.margins: Theme.spacing.medium
            spacing: Theme.spacing.tiny

            LogosText {
                Layout.fillWidth: true
                text: root.isExactOut ? qsTr("You pay at most") : qsTr("You pay")
                color: root.theme.colors.textSecondary
                font.pixelSize: Theme.typography.secondaryText
            }

            LogosText {
                objectName: "swapConfirmedPay"
                Layout.fillWidth: true
                text: qsTr("%1 %2")
                    .arg((root.isExactOut ? root.snapshot.boundValue : root.snapshot.sellAmount) || "")
                    .arg(root.snapshot.sellToken || qsTr("Token"))
                textFormat: Text.PlainText
                color: root.theme.colors.textPrimary
                font.weight: Theme.typography.weightBold
                font.pixelSize: Theme.typography.subtitleText
                wrapMode: Text.WrapAnywhere
            }

            LogosText {
                objectName: "swapConfirmedSellDefinition"
                Layout.fillWidth: true
                text: qsTr("Token definition: %1").arg(root.intent.sellDefinitionId || "")
                textFormat: Text.PlainText
                color: root.theme.colors.textPrimary
                font.family: Theme.typography.mono
                font.pixelSize: Theme.typography.secondaryText
                wrapMode: Text.WrapAnywhere
            }

            LogosText {
                objectName: "swapConfirmedSellHolding"
                Layout.fillWidth: true
                text: qsTr("From account: %1").arg(root.intent.sellHoldingId || "")
                textFormat: Text.PlainText
                color: root.theme.colors.textSecondary
                font.family: Theme.typography.mono
                font.pixelSize: Theme.typography.secondaryText
                wrapMode: Text.WrapAnywhere
            }
        }
    }

    Rectangle {
        Layout.fillWidth: true
        color: root.theme.colors.inputBg
        radius: Theme.spacing.radiusLarge
        implicitHeight: receiveColumn.implicitHeight + 2 * Theme.spacing.medium

        ColumnLayout {
            id: receiveColumn
            anchors.fill: parent
            anchors.margins: Theme.spacing.medium
            spacing: Theme.spacing.tiny

            LogosText {
                Layout.fillWidth: true
                text: root.isExactOut ? qsTr("You receive exactly") : qsTr("You receive at least")
                color: root.theme.colors.textSecondary
                font.pixelSize: Theme.typography.secondaryText
            }

            LogosText {
                objectName: "swapConfirmedReceive"
                Layout.fillWidth: true
                text: qsTr("%1 %2")
                    .arg((root.isExactOut ? root.snapshot.buyAmount : root.snapshot.boundValue) || "")
                    .arg(root.snapshot.buyToken || qsTr("Token"))
                textFormat: Text.PlainText
                color: root.theme.colors.textPrimary
                font.weight: Theme.typography.weightBold
                font.pixelSize: Theme.typography.subtitleText
                wrapMode: Text.WrapAnywhere
            }

            LogosText {
                objectName: "swapConfirmedBuyDefinition"
                Layout.fillWidth: true
                text: qsTr("Token definition: %1").arg(root.intent.buyDefinitionId || "")
                textFormat: Text.PlainText
                color: root.theme.colors.textPrimary
                font.family: Theme.typography.mono
                font.pixelSize: Theme.typography.secondaryText
                wrapMode: Text.WrapAnywhere
            }

            LogosText {
                objectName: "swapConfirmedBuyHolding"
                Layout.fillWidth: true
                text: qsTr("To account: %1").arg(root.intent.buyHoldingId || "")
                textFormat: Text.PlainText
                color: root.theme.colors.textSecondary
                font.family: Theme.typography.mono
                font.pixelSize: Theme.typography.secondaryText
                wrapMode: Text.WrapAnywhere
            }
        }
    }

    LogosNotice {
        Layout.fillWidth: true
        severity: LogosNotice.Warning
        message: qsTr("Symbols are registry labels. Verify the token definition IDs.")
    }

    SwapSummary {
        Layout.fillWidth: true
        theme: root.theme
        swapModeText: root.snapshot.swapModeText || ""
        feeText: root.snapshot.feeAmount || ""
        priceImpactText: root.snapshot.priceImpactPercent || ""
        priceImpactPercent: Number(root.snapshot.priceImpactPercentValue) || 0
        slippageText: root.snapshot.slippageTolerance || ""
        boundLabel: root.isExactOut ? qsTr("Maximum sent") : qsTr("Min received")
        boundText: qsTr("%1 %2")
            .arg(root.snapshot.boundValue || "")
            .arg((root.isExactOut ? root.snapshot.sellToken : root.snapshot.buyToken) || "")
    }
}
