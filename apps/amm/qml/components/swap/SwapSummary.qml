import QtQuick 2.15
import QtQuick.Layouts 1.15

import Logos.Theme

import "../liquidity"

Item {
    id: root

    property var theme
    property string swapModeText: ""
    property string feeText: ""
    property string priceImpactText: ""
    property real priceImpactPercent: 0
    property string slippageText: ""
    // The slippage-bound row adapts to direction: "Min received" (exact input) or
    // "Maximum sent" (exact output).
    property string boundLabel: qsTr("Min received")
    property string boundText: ""

    readonly property color priceImpactColor: {
        if (root.priceImpactPercent > 5) return root.theme.colors.error;
        if (root.priceImpactPercent > 1) return root.theme.colors.warning;
        return root.theme.colors.textPrimary;
    }

    implicitHeight: column.implicitHeight

    ColumnLayout {
        id: column

        anchors.fill: parent
        spacing: Theme.spacing.small

        SummaryRow {
            Layout.fillWidth: true
            visible: root.swapModeText.length > 0
            label: qsTr("Type of swap")
            value: root.swapModeText
        }

        SummaryRow {
            Layout.fillWidth: true
            label: qsTr("Fee")
            value: root.feeText
            valueObjectName: "swapSummaryFee"
        }

        SummaryRow {
            Layout.fillWidth: true
            label: qsTr("Price impact")
            value: root.priceImpactText
            valueColor: root.priceImpactColor
        }

        SummaryRow {
            Layout.fillWidth: true
            visible: root.slippageText.length > 0
            label: qsTr("Slippage tolerance")
            value: root.slippageText
        }

        SummaryRow {
            Layout.fillWidth: true
            label: root.boundLabel
            value: root.boundText
            valueObjectName: "swapSummaryBound"
            valueWrapAnywhere: true
        }
    }
}
