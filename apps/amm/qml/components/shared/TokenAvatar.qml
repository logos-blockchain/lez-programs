import QtQuick

import Logos.Theme
import Logos.Controls

import "TokenVisuals.js" as TokenVisuals

// A token's round avatar: its symbol's first letter on the token's colour.
Rectangle {
    id: root

    required property var theme
    property string symbol: ""
    property int size: Theme.size.controlXSmall
    // A ring in the colour behind it, so overlapping avatars stay apart.
    property bool ringed: false

    width: root.size
    height: root.size
    radius: root.size / 2
    color: root.symbol.length > 0 ? root.theme.tokenColor(root.symbol) : root.theme.colors.noTokenCircle
    border.color: root.theme.colors.cardBg
    border.width: root.ringed ? Theme.size.focusWidth : 0
    Accessible.ignored: true

    LogosText {
        anchors.centerIn: parent
        text: TokenVisuals.letterFor(root.symbol)
        // A token's colour is the same in every theme, so its letter's is too.
        color: root.symbol.length > 0
            ? TokenVisuals.readableOn(root.color, Theme.colors.white, Theme.colors.gray850)
            : Theme.palette.text
        font.pixelSize: root.size >= Theme.size.controlMedium ? Theme.typography.primaryText
                                                              : Theme.typography.secondaryText
        font.weight: Theme.typography.weightBold
        Accessible.ignored: true
    }
}
