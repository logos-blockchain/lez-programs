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
