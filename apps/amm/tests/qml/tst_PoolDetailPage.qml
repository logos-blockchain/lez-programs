import QtQuick
import QtTest

import "../../qml/pages" as Pages

TestCase {
    id: testCase

    name: "PoolDetailPage"
    when: windowShown

    Component {
        id: pageComponent

        Pages.PoolDetailPage {
            height: 800
            pool: ({ "tokenA": "TKA", "tokenB": "TKB" })
        }
    }

    function rectOf(item, page) {
        const p = item.mapToItem(page, 0, 0)
        return { "left": p.x, "right": p.x + item.width, "top": p.y, "bottom": p.y + item.height }
    }

    function overlaps(a, b) {
        return a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
    }

    // The pair's name keeps its whole line: the fee badge and the actions never
    // sit on it, whatever the width.
    function test_pairNameKeepsItsRoom_data() {
        return [
            { "tag": "phone", "width": 390, "wrapped": true },
            { "tag": "tablet", "width": 700, "wrapped": false },
            { "tag": "desktop", "width": 1280, "wrapped": false }
        ]
    }

    function test_pairNameKeepsItsRoom(data) {
        const page = createTemporaryObject(pageComponent, testCase.parent, { "width": data.width })
        verify(page)
        const header = findChild(page, "poolDetailHeader")
        const pair = findChild(page, "poolDetailPairText")
        const badge = findChild(page, "poolDetailFeeText")
        const swap = findChild(page, "poolDetailSwapButton")
        const manage = findChild(page, "poolDetailManageButton")
        verify(header && pair && badge && swap && manage)
        waitForPolish(header)
        wait(0)

        compare(header.wrapped, data.wrapped)
        verify(pair.width >= pair.implicitWidth, "the pair's name is cut: " + pair.width + " < " + pair.implicitWidth)
        const name = rectOf(pair, page)
        for (const other of [badge, swap, manage])
            verify(!overlaps(name, rectOf(other, page)), other.objectName + " sits on the pair's name")
    }

    // Stacked, the cards are as far apart as the cards in a column are.
    function test_stackedCardsAreEvenlySpaced() {
        const page = createTemporaryObject(pageComponent, testCase.parent, { "width": 390 })
        verify(page)
        const body = findChild(page, "poolDetailBody")
        verify(body)
        waitForPolish(body)
        compare(body.sideBySide, false)
        const fillers = []
        for (const child of body.children)
            collectFillers(child, fillers)
        compare(fillers.length, 2)
        for (const filler of fillers)
            verify(!filler.visible, "a filler takes room between stacked cards")
    }

    function collectFillers(item, out) {
        if (item.objectName === "poolDetailFiller")
            out.push(item)
        for (let i = 0; i < item.children.length; ++i)
            collectFillers(item.children[i], out)
    }
}
