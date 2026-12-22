.pragma library

// Shared derivation helpers for a token's display avatar (color + letter).
// The registry token list (see AmmUiBackend::tokenList) only
// carries symbol/name/definitionId/holding/decimals — no color/letter — so
// every place that used to read token.color/token.letter derives them here
// instead, deterministically from the token's symbol. The colours themselves
// are AmmTheme.tokenPalette's, design-system tokens.

function letterFor(symbol) {
    return (symbol && symbol.length > 0) ? symbol.charAt(0).toUpperCase() : "?";
}

// Which of `count` colours a symbol gets.
function indexFor(symbol, count) {
    if (!symbol || symbol.length === 0 || count <= 0)
        return 0;

    var hash = 0;
    for (var i = 0; i < symbol.length; i++)
        hash = (hash * 31 + symbol.charCodeAt(i)) >>> 0;

    return hash % count;
}

// The WCAG relative luminance of a QML color (channels 0..1).
function luminance(color) {
    function channel(c) {
        return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
    }
    return 0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b);
}

// Of `light` and `dark`, the one that reads better on `background`.
function readableOn(background, light, dark) {
    var bg = luminance(background);
    var onLight = (luminance(light) + 0.05) / (bg + 0.05);
    var onDark = (bg + 0.05) / (luminance(dark) + 0.05);
    return onLight >= onDark ? light : dark;
}
