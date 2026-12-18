import QtQuick
import QtQuick.Layouts

import Logos.Theme

// A hairline between the parts of a card.
Rectangle {
    Layout.fillWidth: true
    Layout.preferredHeight: Theme.size.borderWidth
    color: Theme.palette.borderHairline
}
