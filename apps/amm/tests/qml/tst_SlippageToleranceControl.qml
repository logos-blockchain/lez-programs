import QtQuick
import QtTest

import "../../qml/components/shared" as Shared

TestCase {
    id: testCase

    name: "SlippageToleranceControl"
    when: windowShown

    Component {
        id: controlComponent

        Shared.SlippageToleranceControl {
            width: 400
            tolerancePercent: 0.5
            customText: "0.5"
            onToleranceChangeRequested: function(value) { tolerancePercent = value }
        }
    }

    // Escape puts the previous value back and leaves the field: typing after it
    // changes nothing, and Tab commits nothing.
    function test_escapeRestoresAndLeavesTheField() {
        const control = createTemporaryObject(controlComponent, testCase.parent)
        verify(control)
        const field = findChild(control, "slippageCustomField")
        verify(field)
        field.textInput.forceActiveFocus()
        tryCompare(field.textInput, "activeFocus", true)
        field.textInput.selectAll()
        keyClick(Qt.Key_5)
        keyClick(Qt.Key_0)
        compare(control.customText, "50")

        keyClick(Qt.Key_Escape)
        compare(field.textInput.activeFocus, false)
        compare(field.text, "0.5")

        keyClick(Qt.Key_9)
        keyClick(Qt.Key_Tab)
        compare(field.text, "0.5")
        compare(control.tolerancePercent, 0.5)
    }
}
