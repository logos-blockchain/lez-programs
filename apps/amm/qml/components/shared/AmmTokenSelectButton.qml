pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

import Logos.Theme
import Logos.Icons
import Logos.Controls

import "TokenVisuals.js" as TokenVisuals

// A pill naming a token, with its avatar: opens the token picker.
Button {
    id: root

    required property var theme
    property bool hasToken: false
    property color tokenColor: root.theme.colors.noTokenCircle
    property string tokenLetter: ""
    property bool showIndicator: true
    property bool invalid: false
    property real maximumTextWidth: 112

    implicitWidth: Math.max(contentRow.implicitWidth + leftPadding + rightPadding,
                            Theme.touch ? Theme.size.touchTarget : 0)
    implicitHeight: Theme.touch ? Theme.size.touchTarget : Theme.size.controlLarge
    leftPadding: Theme.spacing.medium
    rightPadding: Theme.spacing.medium
    hoverEnabled: true

    contentItem: RowLayout {
        id: contentRow

        spacing: Theme.spacing.small

        Rectangle {
            Layout.preferredWidth: Theme.size.controlXSmall
            Layout.preferredHeight: Theme.size.controlXSmall
            visible: root.hasToken
            radius: width / 2
            color: root.tokenColor

            LogosText {
                anchors.centerIn: parent
                text: root.tokenLetter
                color: TokenVisuals.readableOn(root.tokenColor, Theme.colors.white, Theme.colors.gray850)
                font.pixelSize: Theme.typography.secondaryText
                font.weight: Theme.typography.weightBold
            }
        }

        LogosText {
            Layout.fillWidth: true
            Layout.maximumWidth: root.maximumTextWidth
            text: root.text
            color: root.enabled
                   ? root.theme.colors.textPrimary
                   : root.theme.colors.textPlaceholder
            font.pixelSize: Theme.typography.primaryText
            font.weight: root.hasToken ? Theme.typography.weightMedium : Theme.typography.weightRegular
            elide: Text.ElideRight
        }

        LogosIcon {
            visible: root.showIndicator
            Layout.preferredWidth: Theme.size.iconXSmall
            Layout.preferredHeight: Theme.size.iconXSmall
            source: LogosIcons.triangleDown
            color: root.enabled
                   ? root.theme.colors.textSecondary
                   : root.theme.colors.textPlaceholder
        }
    }

    background: Rectangle {
        radius: height / 2
        color: root.pressed
               ? root.theme.colors.selection
               : root.hovered || root.activeFocus
                 ? root.theme.colors.panelHoverBg
                 : root.theme.colors.panelBg
        border.width: root.invalid || root.activeFocus ? Theme.size.borderWidth : 0
        border.color: root.invalid ? root.theme.colors.error : root.theme.colors.ctaBg
    }
}
