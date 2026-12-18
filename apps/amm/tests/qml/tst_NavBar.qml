import QtQuick
import QtTest

import "../../qml/chrome" as Chrome

TestCase {
    id: testCase

    name: "NavBar"
    when: windowShown
    width: 1280
    height: 400

    Component {
        id: navBarComponent

        Chrome.NavBar {
            width: 1280
        }
    }

    SignalSpy {
        id: tabChangedSpy

        signalName: "tabChanged"
    }

    function createNavBar() {
        const navBar = createTemporaryObject(navBarComponent, testCase.parent)
        verify(navBar)
        tabChangedSpy.target = navBar
        tabChangedSpy.clear()
        return navBar
    }

    function focusTab(navBar, index) {
        const tab = findChild(navBar, "navTab" + index)
        verify(tab)
        tab.forceActiveFocus(Qt.TabFocusReason)
        tryCompare(tab, "activeFocus", true)
        return tab
    }

    // A click switches once, and a click on the current tab selects it again
    // (back to the list from a pool's details).
    function test_clickSwitchesOnce() {
        const navBar = createNavBar()
        const explore = findChild(navBar, "navTab1")
        tryVerify(() => explore.width > 0 && explore.visible)
        waitForPolish(navBar)
        mouseClick(explore)
        compare(navBar.currentIndex, 1)
        compare(tabChangedSpy.count, 1)
        wait(0)
        mouseClick(explore)
        compare(tabChangedSpy.count, 2)
    }

    // The arrow keys move between tabs; the page follows the checked tab.
    function test_arrowKeysShowTheTabsPage() {
        const navBar = createNavBar()
        focusTab(navBar, 0)
        keyClick(Qt.Key_Right)
        compare(navBar.currentIndex, 1)
        compare(navBar.currentSubIndex, 0)
        verify(tabChangedSpy.count > 0)
        keyClick(Qt.Key_Left)
        compare(navBar.currentIndex, 0)
    }

    // An arrow key onto a tab with a menu opens the menu, and the entry picked
    // there chooses the page. Escape leaves the page as it was.
    function test_arrowKeyOpensATabsMenu() {
        const navBar = createNavBar()
        focusTab(navBar, 0)
        keyClick(Qt.Key_Right)
        compare(navBar.currentIndex, 1)
        keyClick(Qt.Key_Right)
        const menu = findChild(navBar, "navTab2").menu
        verify(menu)
        tryCompare(menu, "opened", true)
        compare(navBar.currentIndex, 1)
        keyClick(Qt.Key_Escape)
        tryCompare(menu, "visible", false)
        compare(navBar.currentIndex, 1)
        compare(findChild(navBar, "navTab1").checked, true)

        focusTab(navBar, 2)
        keyClick(Qt.Key_Return)
        tryCompare(menu, "opened", true)
        keyClick(Qt.Key_Down)
        keyClick(Qt.Key_Down)
        keyClick(Qt.Key_Return)
        tryCompare(menu, "visible", false)
        compare(navBar.currentIndex, 2)
        compare(navBar.currentSubIndex, 1)
    }
}
