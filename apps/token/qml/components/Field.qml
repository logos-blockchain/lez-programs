import QtQuick
import QtQuick.Layouts

import Logos.Theme
import Logos.Controls

// A LogosTextField that says when the user edits it, as TextField's
// textEdited does, and shows account ids in a fixed-width face.
LogosTextField {
    id: root

    property bool mono: false
    property int inputMethodHints: Qt.ImhNone

    signal textEdited()

    Layout.fillWidth: true
    textInput.font.family: root.mono ? Theme.typography.mono : Theme.typography.publicSans
    textInput.inputMethodHints: root.inputMethodHints
    textInput.selectByMouse: true

    Connections {
        target: root.textInput
        function onTextEdited() { root.textEdited() }
    }
}
