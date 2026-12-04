import QtQuick
import QtQuick.Controls.Basic

import Logos.Theme

Button {
    id: root

    property url iconSource
    property string accessibleName: ""
    property color iconColor: Theme.palette.textSubtle

    implicitWidth: Theme.touch ? Theme.size.touchTarget : Theme.size.controlMedium
    implicitHeight: implicitWidth
    display: AbstractButton.IconOnly
    hoverEnabled: true

    Accessible.name: root.accessibleName
    ToolTip.text: root.accessibleName
    ToolTip.visible: root.hovered && root.accessibleName.length > 0

    icon.source: root.iconSource
    icon.width: Theme.size.iconMedium
    icon.height: Theme.size.iconMedium
    icon.color: root.iconColor

    background: Rectangle {
        color: root.pressed ? Theme.palette.border : root.hovered || root.activeFocus ? Theme.palette.backgroundTertiary : "transparent"
        radius: Theme.spacing.radiusMedium
        border.width: root.activeFocus ? Theme.size.borderWidth : 0
        border.color: Theme.palette.primary
    }
}
