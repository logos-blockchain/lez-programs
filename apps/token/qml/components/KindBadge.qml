import QtQuick

import Logos.Theme
import Logos.Controls

// Fungible in the primary colour, non-fungible in the info colour.
LogosBadge {
    property bool fungible: true

    color: fungible ? Theme.palette.primary : Theme.palette.info
}
