import QtQuick

import Logos.Controls

// One of a row of filters; the chosen one is filled.
LogosButton {
    property bool selected: false

    compact: true
    variant: selected ? LogosButton.Variant.Primary : LogosButton.Variant.Secondary
}
