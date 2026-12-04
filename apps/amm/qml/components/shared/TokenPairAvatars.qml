import QtQuick

import Logos.Theme

// A pair's two token avatars, the second tucked behind the first.
Item {
    id: root

    required property var theme
    property string symbolA: ""
    property string symbolB: ""
    property int size: Theme.size.controlXSmall

    implicitWidth: Math.round(root.size * 1.6)
    implicitHeight: root.size
    Accessible.ignored: true

    TokenAvatar {
        theme: root.theme
        symbol: root.symbolA
        size: root.size
        ringed: true
        z: 1
    }

    TokenAvatar {
        x: root.implicitWidth - root.size
        theme: root.theme
        symbol: root.symbolB
        size: root.size
        ringed: true
    }
}
