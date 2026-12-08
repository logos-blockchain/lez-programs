import QtQuick
import QtTest

import Logos.Icons

import "../../qml" as App

// The app's root loads on each design system scripts/test-apps.sh runs, the
// oldest Basecamp's included: a property that design system lacks fails the
// whole view, every page with it.
Item {
    id: root

    width: 1280
    height: 800

    // Basecamp's `logos` before the backend is ready.
    QtObject {
        id: logos

        signal viewModuleReadyChanged(string moduleName, bool isReady)

        function module(name) { return null }
        function model(name, model) { return null }
        function isViewModuleReady(name) { return false }
        function watch(result, success, failure) {}
    }

    Component {
        id: appComponent

        App.Main {}
    }

    TestCase {
        name: "Main"
        when: windowShown

        function test_loads_data() {
            return [
                { "tag": "phone", "width": 390 },
                { "tag": "desktop", "width": 1280 }
            ]
        }

        function test_loads(data) {
            const app = createTemporaryObject(appComponent, root, { "width": data.width, "height": 800 })
            verify(app, "Main.qml failed to load")
            compare(app.objectName, "ammApp")
            verify(!app.ready)
        }

        function iconButton(item, source) {
            if (item.iconImage !== undefined && String(item.iconSource) === String(source))
                return item
            for (let i = 0; i < item.children.length; ++i) {
                const found = iconButton(item.children[i], source)
                if (found)
                    return found
            }
            return null
        }

        function test_iconsLoad_data() {
            return test_loads_data()
        }

        // The icons are SVGs: without Qt's SVG image plugin they fail to
        // decode, and the buttons show nothing.
        function test_iconsLoad(data) {
            const app = createTemporaryObject(appComponent, root, { "width": data.width, "height": 800 })
            verify(app)
            const menu = iconButton(app, LogosIcons.more)
            verify(menu, "no page bar menu button")
            tryCompare(menu.iconImage, "status", Image.Ready)
            const swapDirection = findChild(app, "swapDirectionButton")
            verify(swapDirection)
            tryCompare(swapDirection.iconImage, "status", Image.Ready)
        }
    }
}
