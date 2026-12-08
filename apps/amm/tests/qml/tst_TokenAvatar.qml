import QtQuick
import QtTest

import Logos.Theme

import "../../qml/components/liquidity" as Liquidity
import "../../qml/components/shared" as Shared
import "../../qml/components/shared/TokenVisuals.js" as TokenVisuals

TestCase {
    id: testCase

    name: "TokenAvatar"

    Liquidity.AmmTheme {
        id: ammTheme
    }

    Component {
        id: avatarComponent

        Shared.TokenAvatar {
            theme: ammTheme
        }
    }

    function letterOf(avatar) {
        for (let i = 0; i < avatar.children.length; ++i) {
            if (avatar.children[i].text !== undefined)
                return avatar.children[i]
        }
        return null
    }

    // A token's colour is the same in every theme, so its letter's is too: the
    // more readable of white and dark on it. Without a token, the circle is the
    // theme's and so is its "?".
    function test_letterReadsOnItsCircle() {
        const avatar = createTemporaryObject(avatarComponent, testCase, { "symbol": "TKA" })
        compare(letterOf(avatar).text, "T")
        for (const background of ammTheme.tokenPalette) {
            const letter = TokenVisuals.readableOn(background, Theme.colors.white, Theme.colors.gray850)
            const other = Qt.colorEqual(letter, Theme.colors.white) ? Theme.colors.gray850 : Theme.colors.white
            verify(contrast(letter, background) >= contrast(other, background), String(background))
        }
        compare(TokenVisuals.readableOn(Theme.colors.yellow500, Theme.colors.white, Theme.colors.gray850),
                Theme.colors.gray850)
        verify(Qt.colorEqual(letterOf(avatar).color,
                             TokenVisuals.readableOn(avatar.color, Theme.colors.white, Theme.colors.gray850)))

        const none = createTemporaryObject(avatarComponent, testCase, { "symbol": "" })
        compare(letterOf(none).text, "?")
        compare(letterOf(none).color, Theme.palette.text)
    }

    function contrast(a, b) {
        const la = TokenVisuals.luminance(a)
        const lb = TokenVisuals.luminance(b)
        return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05)
    }
}
