import QtQuick
import QtQuick.Layouts

import Logos.Theme
import Logos.Controls

// The heading of a part of a card.
LogosText {
    Layout.fillWidth: true
    font.pixelSize: Theme.typography.subtitleText
    font.weight: Theme.typography.weightBold
    wrapMode: Text.Wrap
}
