import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

import Logos.Theme
import Logos.Controls

Item {
    id: root

    property string title: qsTr("Transaction submitted")
    property string transactionId: ""
    readonly property bool base58Shape: root.transactionId.length > 0
        && /^[1-9A-HJ-NP-Za-km-z]+$/.test(root.transactionId)

    implicitWidth: 420
    implicitHeight: resultCard.implicitHeight

    Rectangle {
        id: resultCard
        anchors.left: parent.left
        anchors.right: parent.right
        implicitHeight: resultContent.implicitHeight + 2 * resultContent.anchors.margins
        color: Theme.palette.backgroundSecondary
        border.color: Theme.palette.border
        border.width: Theme.size.borderWidth
        radius: Theme.spacing.radiusLarge

        ColumnLayout {
            id: resultContent
            anchors.fill: parent
            anchors.margins: Theme.spacing.large
            spacing: Theme.spacing.medium

            LogosText {
                Layout.fillWidth: true
                text: root.title
                color: Theme.palette.text
                font.weight: Theme.typography.weightBold
                font.pixelSize: Theme.typography.subtitleText
                wrapMode: Text.WordWrap
            }

            LogosText {
                Layout.fillWidth: true
                text: qsTr("Transaction ID")
                color: Theme.palette.textSecondary
                font.pixelSize: Theme.typography.secondaryText
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Theme.spacing.small

                LogosText {
                    id: transactionLabel
                    objectName: "submittedTransactionId"
                    Layout.fillWidth: true
                    text: root.transactionId
                    color: Theme.palette.text
                    font.family: Theme.typography.mono
                    wrapMode: Text.WrapAnywhere
                    Accessible.name: qsTr("Transaction ID %1").arg(root.transactionId)
                }

                LogosCopyButton {
                    objectName: "copySubmittedTransactionButton"
                    enabled: root.transactionId.length > 0
                    value: root.transactionId
                    Accessible.name: qsTr("Copy transaction ID")
                }
            }
        }
    }
}
