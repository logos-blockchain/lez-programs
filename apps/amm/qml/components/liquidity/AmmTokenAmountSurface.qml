pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

import Logos.Theme
import Logos.Controls
import Logos.Layouts

Rectangle {
    id: root

    required property var theme
    property string label: ""
    property string amount: ""
    property string supportingText: ""
    property string errorText: ""
    property string supportingActionText: ""
    property bool readOnly: false
    property bool muted: false
    property bool invalid: root.errorText.length > 0
    property Component accessory
    property real accessoryWidth: 0
    property real accessoryHeight: 0
    property Component adjustment
    property real adjustmentWidth: 0
    property real adjustmentHeight: 0
    // Optional full-width content rendered inside the card, below the amount/token
    // row (e.g. the create-pool account selector). Null → the card is unchanged.
    property Component footer
    property real footerHeight: 0
    readonly property bool footerActive: root.footer !== null
    // The accessory is under the amount, not beside it.
    readonly property bool stacked: contentRow.wrapped
    property alias footerItem: footerLoader.item

    signal amountEdited(string value)
    signal amountEditingFinished(string value)
    signal supportingActionClicked

    implicitHeight: root.footerActive
                    ? Math.max(110, contentRow.implicitHeight + root.footerHeight + 30)
                    : Math.max(110, contentRow.implicitHeight + 24)
    radius: Theme.spacing.radiusXlarge
    color: root.muted ? root.theme.colors.panelBg : root.theme.colors.inputBg
    border.color: root.invalid
                  ? root.theme.colors.error
                  : amountInput.activeFocus
                    ? root.theme.colors.ctaBg
                    : "transparent"
    border.width: Theme.size.borderWidth

    Binding {
        target: amountInput
        property: "text"
        value: root.amount
    }

    // The amount, and the token beside it while the amount keeps its room;
    // under it on a narrow card.
    LogosItemLayout {
        id: contentRow

        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.leftMargin: Theme.spacing.large
        anchors.rightMargin: Theme.spacing.large
        anchors.topMargin: Theme.spacing.medium
        spacing: Theme.spacing.medium

        ColumnLayout {
            spacing: Theme.spacing.tiny

            LogosText {
                text: root.label
                color: root.theme.colors.textSecondary
                font.pixelSize: Theme.typography.primaryText
                elide: Text.ElideRight
                Layout.fillWidth: true
            }

            LogosText {
                Layout.fillWidth: true
                visible: root.errorText.length > 0
                text: root.errorText
                color: root.theme.colors.error
                font.pixelSize: Theme.typography.secondaryText
                wrapMode: Text.Wrap
            }

            Item {
                Layout.fillWidth: true
                Layout.preferredHeight: Theme.size.controlXLarge

                TextInput {
                    id: amountInput

                    anchors.fill: parent
                    readOnly: root.readOnly
                    color: root.readOnly || root.muted
                           ? root.theme.colors.textSecondary
                           : root.theme.colors.textPrimary
                    font.pixelSize: {
                        var length = Math.max(1, String(root.amount || "0").length)
                        return Math.max(Theme.typography.primaryText,
                                        Math.min(Theme.typography.pageTitleText, Math.floor(width / (length * 0.68))))
                    }
                    font.weight: Theme.typography.weightBold
                    horizontalAlignment: Text.AlignLeft
                    selectionColor: root.theme.colors.selection
                    selectedTextColor: root.theme.colors.textPrimary
                    clip: true
                    inputMethodHints: Qt.ImhFormattedNumbersOnly
                    maximumLength: 80
                    validator: RegularExpressionValidator {
                        regularExpression: /^[0-9]*\.?[0-9]*$/
                    }

                    Accessible.name: root.label

                    onTextEdited: {
                        if (!root.readOnly)
                            root.amountEdited(text)
                    }
                    onEditingFinished: {
                        if (!root.readOnly)
                            root.amountEditingFinished(text)
                    }
                }

                LogosText {
                    anchors.fill: parent
                    text: "0"
                    color: root.theme.colors.textPlaceholder
                    font: amountInput.font
                    visible: amountInput.text === "" && !amountInput.activeFocus
                    verticalAlignment: Text.AlignVCenter
                }
            }

            // The price field (or Max) and the help beside it, the help under
            // them where the card is narrow.
            LogosItemLayout {
                Layout.fillWidth: true
                spacing: Theme.spacing.small

                leading: Button {
                    id: supportingAction

                    visible: root.supportingActionText.length > 0
                    enabled: visible && !root.readOnly
                    implicitWidth: Math.max(Theme.size.controlLarge, implicitContentWidth + leftPadding + rightPadding)
                    implicitHeight: Theme.size.controlXSmall
                    leftPadding: Theme.spacing.tiny
                    rightPadding: Theme.spacing.tiny
                    text: root.supportingActionText
                    hoverEnabled: true
                    Accessible.name: text
                    onClicked: root.supportingActionClicked()

                    contentItem: LogosText {
                        text: supportingAction.text
                        color: supportingAction.enabled
                               ? root.theme.colors.ctaBg
                               : root.theme.colors.textPlaceholder
                        font.pixelSize: Theme.typography.secondaryText
                        font.weight: Theme.typography.weightBold
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                    }

                    background: Rectangle {
                        radius: Theme.spacing.radiusMedium
                        color: supportingAction.hovered || supportingAction.activeFocus
                               ? root.theme.colors.selection : "transparent"
                    }
                }

                Loader {
                    active: root.adjustment !== null
                    visible: active
                    sourceComponent: root.adjustment
                    Layout.maximumWidth: active ? root.adjustmentWidth : 0
                    Layout.preferredHeight: active ? root.adjustmentHeight : 0
                }

                meta: LogosText {
                    Layout.fillWidth: true
                    Layout.preferredWidth: implicitWidth
                    text: root.supportingText
                    color: root.theme.colors.textSecondary
                    font.pixelSize: Theme.typography.secondaryText
                    horizontalAlignment: root.adjustment !== null
                                         || root.supportingActionText.length > 0
                                         ? Text.AlignRight : Text.AlignLeft
                    wrapMode: Text.Wrap
                    visible: text.length > 0
                }
            }
        }

        meta: Loader {
            sourceComponent: root.accessory
            visible: status === Loader.Ready
            Layout.alignment: Qt.AlignTop
            Layout.preferredWidth: root.accessoryWidth
            Layout.preferredHeight: root.accessoryHeight
        }
    }

    Loader {
        id: footerLoader

        active: root.footerActive
        visible: active
        sourceComponent: root.footer
        height: active ? root.footerHeight : 0
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.leftMargin: Theme.spacing.large
        anchors.rightMargin: Theme.spacing.large
        anchors.bottomMargin: active ? Theme.spacing.medium : 0
    }
}
