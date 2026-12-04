import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

import Logos.Theme
import Logos.Controls
import Logos.Layouts

ItemDelegate {
    id: root

    required property int index
    required property string name
    required property string address
    required property string balance
    required property bool isPublic

    leftPadding: Theme.spacing.medium
    rightPadding: Theme.spacing.small
    topPadding: Theme.spacing.medium
    bottomPadding: Theme.spacing.medium

    Accessible.name: qsTr("%1, balance %2").arg(root.name).arg(root.balance || "0")

    background: Rectangle {
        color: root.highlighted || root.hovered ? Theme.palette.backgroundTertiary : Theme.palette.backgroundSecondary
        radius: Theme.spacing.radiusMedium
        border.width: root.activeFocus ? Theme.size.borderWidth : 0
        border.color: Theme.palette.primary
    }

    contentItem: ColumnLayout {
        spacing: Theme.spacing.small

        LogosItemLayout {
            Layout.fillWidth: true
            spacing: Theme.spacing.small

            RowLayout {
                spacing: Theme.spacing.small

                LogosText {
                    Layout.fillWidth: true
                    Layout.maximumWidth: implicitWidth
                    text: root.name
                    color: Theme.palette.text
                    font.weight: Theme.typography.weightBold
                    elide: Text.ElideRight
                }

                LogosBadge {
                    text: root.isPublic ? qsTr("Public") : qsTr("Private")
                    color: Theme.palette.textSecondary
                }

                Item { Layout.fillWidth: true }
            }

            meta: LogosText {
                Layout.preferredWidth: implicitWidth
                text: root.balance.length > 0 ? root.balance : "-"
                color: Theme.palette.text
                font.weight: Theme.typography.weightBold
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Theme.spacing.tiny

            LogosText {
                Layout.fillWidth: true
                text: root.address
                color: Theme.palette.textSecondary
                font.family: Theme.typography.mono
                font.pixelSize: Theme.typography.secondaryText
                elide: Text.ElideMiddle
            }

            LogosCopyButton {
                visible: root.address.length > 0
                value: root.address
                Accessible.name: qsTr("Copy address")
            }
        }
    }
}
