import QtQml

import Logos.Theme

import "../shared/TokenVisuals.js" as TokenVisuals

// The AMM's colour roles, each a design-system token. Basecamp chooses the
// theme; the app only reads it.
QtObject {
    readonly property var colors: ({
        "background": Theme.palette.background,
        "cardBg": Theme.palette.backgroundTertiary,
        "inputBg": Theme.palette.backgroundInset,
        "panelBg": Theme.palette.backgroundSecondary,
        "panelHoverBg": Theme.palette.surfaceRaised,
        "textPrimary": Theme.palette.text,
        "textSecondary": Theme.palette.textSecondary,
        "textPlaceholder": Theme.palette.textTertiary,
        "border": Theme.palette.borderSubtle,
        "borderStrong": Theme.palette.border,
        "divider": Theme.palette.borderHairline,
        "ctaBg": Theme.palette.primary,
        "ctaHoverBg": Theme.palette.primaryHover,
        "ctaPressedBg": Theme.palette.primaryPressed,
        "ctaText": Theme.palette.primaryForeground,
        "selection": Theme.colors.getColor(Theme.palette.primary, 0.15),
        "selectionText": Theme.palette.primarySoft,
        "focus": Theme.palette.focus,
        "noTokenCircle": Theme.palette.surface,
        "success": Theme.palette.success,
        "warning": Theme.palette.warning,
        "error": Theme.palette.error
    })

    // Token avatars' colours, one per symbol (TokenVisuals.indexFor).
    readonly property var tokenPalette: [
        Theme.colors.blue400, Theme.colors.blue600, Theme.colors.green700, Theme.colors.orange600,
        Theme.colors.cyan500, Theme.colors.red400, Theme.colors.green400, Theme.colors.yellow500
    ]

    function tokenColor(symbol) {
        return tokenPalette[TokenVisuals.indexFor(symbol, tokenPalette.length)]
    }
}
