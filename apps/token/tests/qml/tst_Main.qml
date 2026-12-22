import QtQuick
import QtTest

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
            compare(app.objectName, "tokenApp")
            verify(!app.ready)
        }
    }
}
