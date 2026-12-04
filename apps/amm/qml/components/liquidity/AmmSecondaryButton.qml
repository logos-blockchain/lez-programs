import QtQuick

import Logos.Controls

// The second action in a pair (e.g. "Add liquidity" next to "Swap"), where only
// one carries the primary fill: the design system's secondary button.
LogosButton {
    required property var theme

    variant: LogosButton.Variant.Secondary
    Accessible.name: text
}
