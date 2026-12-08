import QtQuick

import Logos.Controls

// The AMM's main action: the design system's primary button. `theme` stays so
// call sites need no change.
LogosButton {
    required property var theme

    variant: LogosButton.Variant.Primary
    Accessible.name: text
}
