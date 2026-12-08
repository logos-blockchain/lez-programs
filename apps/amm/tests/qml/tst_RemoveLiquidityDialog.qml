import QtQuick
import QtTest

import "../../qml/components/liquidity" as Liquidity

TestCase {
    id: testCase

    name: "RemoveLiquidityDialog"
    when: windowShown

    property real initialWidth: 0

    Liquidity.AmmTheme {
        id: ammTheme
    }

    QtObject {
        id: fakeRuntime

        function watch(reply, onSuccess, onError) {
            Qt.callLater(function() { onSuccess(reply) })
        }
    }

    QtObject {
        id: fakeBackend

        property int quotes: 0

        function removeLiquidityQuote(request) {
            quotes++
            return {
                "status": "ok",
                "amountA": "10",
                "amountB": "20",
                "minimumAmountA": "9",
                "minimumAmountB": "19"
            }
        }
    }

    Component {
        id: dialogComponent

        Liquidity.RemoveLiquidityDialog {
            theme: ammTheme
            backend: fakeBackend
            runtime: fakeRuntime
        }
    }

    function initTestCase() {
        testCase.initialWidth = testCase.parent.width
    }

    function cleanup() {
        testCase.parent.width = testCase.initialWidth
    }

    function openAt(width) {
        testCase.parent.width = width
        fakeBackend.quotes = 0
        var dialog = createTemporaryObject(dialogComponent, testCase.parent, { "parent": testCase.parent })
        verify(dialog)
        dialog.openFor({
            "symbolA": "A",
            "symbolB": "B",
            "tokenAId": "a",
            "tokenBId": "b",
            "lpBalance": "1000",
            "lpHoldingId": "lp1",
            "lpHoldings": [],
            "holdingAId": "ha",
            "holdingBId": "hb"
        })
        return dialog
    }

    // On a phone the dialog slides in as a sheet, and `opened` turns true only
    // once that has finished: the preview must not wait for it.
    function test_opensWithAPreview_data() {
        return [
            { "tag": "desktop", "width": 1280, "sheet": false },
            { "tag": "phone", "width": 390, "sheet": true }
        ]
    }

    function test_opensWithAPreview(data) {
        var dialog = openAt(data.width)
        compare(dialog.sheet, data.sheet)
        tryCompare(dialog, "quoteReady", true)
        compare(fakeBackend.quotes, 1)
        compare(dialog.amountA, "10")
    }
}
