import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

import Logos.Theme
import Logos.Controls

ItemDelegate {
    id: root

    required property string name
    required property string balance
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

    signal makePrimaryRequested(string address)
    signal renameRequested(string address, string alias)

    leftPadding: Theme.spacing.medium
    rightPadding: Theme.spacing.small
    topPadding: Theme.spacing.small
    bottomPadding: Theme.spacing.small
    objectName: "walletAccountDelegate"
    enabled: root.section !== "hidden"
    Accessible.name: root.isPrimary
        ? qsTr("%1, primary account, %2").arg(root.name).arg(nativeBalance.text)
        : qsTr("%1, %2").arg(root.name).arg(nativeBalance.text)

    function kindLabel() {
        if (root.kind === "user")
            return qsTr("User")
        if (root.kind === "private")
            return qsTr("Account")
        if (root.accountType.length > 0)
            return root.accountType
        return root.kind === "unknown" ? qsTr("Unknown") : qsTr("Program")
    }

    background: Rectangle {
        color: root.isPrimary || root.hovered ? Theme.palette.backgroundTertiary : Theme.palette.backgroundSecondary
        radius: Theme.spacing.radiusMedium
        border.width: root.activeFocus || root.isPrimary ? Theme.size.borderWidth : 0
        border.color: Theme.palette.primary
    }

    contentItem: ColumnLayout {
        spacing: Theme.spacing.small

        RowLayout {
            Layout.fillWidth: true
            spacing: Theme.spacing.small

            LogosText {
                Layout.fillWidth: true
                textFormat: Text.PlainText
                text: root.name
                color: Theme.palette.text
                font.weight: Theme.typography.weightBold
                elide: Text.ElideRight
            }

            LogosText {
                visible: root.isPrimary
                text: qsTr("Primary")
                color: Theme.palette.primary
                font.pixelSize: Theme.typography.secondaryText
                font.weight: Theme.typography.weightBold
            }

            LogosText {
                Layout.maximumWidth: root.width / 3
                elide: Text.ElideRight
                text: root.kindLabel()
                color: Theme.palette.textSecondary
                font.pixelSize: Theme.typography.secondaryText
            }

            LogosText {
                text: root.visibility === "private" ? qsTr("Private") : qsTr("Public")
                color: Theme.palette.textSecondary
                font.pixelSize: Theme.typography.secondaryText
            }
        }

        LogosText {
            id: nativeBalance
            objectName: "walletNativeBalance"
            Layout.fillWidth: true
            text: qsTr("Native balance: %1").arg(root.balance || qsTr("Unavailable"))
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
        }

        LogosText {
            objectName: "walletProgramName"
            visible: root.section === "advanced" && root.programName.length > 0
            Layout.fillWidth: true
            text: qsTr("Program: %1").arg(root.programName)
            color: Theme.palette.textSecondary
            font.pixelSize: Theme.typography.secondaryText
            elide: Text.ElideRight
        }

        ColumnLayout {
            visible: root.section === "advanced" && root.decodedData.length > 0
            Layout.fillWidth: true
            spacing: Theme.spacing.tiny

            LogosText {
                objectName: "walletDecodedDataLabel"
                text: qsTr("Decoded data")
                color: Theme.palette.textSecondary
                font.pixelSize: Theme.typography.secondaryText
            }

            Rectangle {
                objectName: "walletDecodedDataBox"
                Layout.fillWidth: true
                implicitHeight: decodedDataText.implicitHeight + 2 * Theme.spacing.small
                color: Theme.palette.backgroundSecondary
                radius: Theme.spacing.radiusMedium
                border.width: Theme.size.borderWidth
                border.color: Theme.palette.border

                Text {
                    id: decodedDataText
                    objectName: "walletDecodedData"
                    anchors.fill: parent
                    anchors.margins: Theme.spacing.small
                    text: root.decodedData
                    color: Theme.palette.text
                    font.family: Theme.typography.mono
                    font.pixelSize: Theme.typography.secondaryText
                    textFormat: Text.PlainText
                    wrapMode: Text.WrapAnywhere
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Theme.spacing.tiny

            LogosText {
                Layout.fillWidth: true
                text: root.displayAddress
                color: Theme.palette.textSecondary
                font.family: Theme.typography.mono
                font.pixelSize: Theme.typography.secondaryText
                elide: Text.ElideMiddle
            }

            LogosCopyButton {
                visible: root.displayAddress.length > 0
                value: root.displayAddress
                Accessible.name: qsTr("Copy address")
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Theme.spacing.small

            LogosButton {
                objectName: "walletRenameButton"
                text: qsTr("Rename")
                compact: true
                onClicked: root.renameRequested(root.address, root.alias)
            }

            Item { Layout.fillWidth: true }

            LogosButton {
                objectName: "walletMakePrimaryButton"
                visible: root.canBePrimary && !root.isPrimary
                text: qsTr("Make primary")
                compact: true
                onClicked: root.makePrimaryRequested(root.address)
            }
        }
    }

    onClicked: {
        if (root.canBePrimary && !root.isPrimary)
            root.makePrimaryRequested(root.address)
    }
}
