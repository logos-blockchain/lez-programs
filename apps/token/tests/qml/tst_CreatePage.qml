import QtQuick
import QtTest

import "../../qml/pages"

Item {
    id: root

    width: 1200
    height: 900

    Component {
        id: backendComponent

        QtObject {
            property bool isWalletOpen: true
            property string syncStatus: "ready"
            property bool initialSync: false
            property int createCalls: 0

            function createFungible(_definitionId, _holdingId, _name, _supply, _authority) {
                ++createCalls
                return ({})
            }
        }
    }

    Component {
        id: runtimeComponent

        QtObject {
            property var successCallback: null
            property var failureCallback: null

            function watch(_result, success, failure) {
                successCallback = success
                failureCallback = failure
            }

            function finishSuccess() {
                const callback = successCallback
                successCallback = null
                failureCallback = null
                if (callback)
                    callback({ status: "ok", transactionId: "a".repeat(64) })
            }

            function finishFailure() {
                const callback = failureCallback
                successCallback = null
                failureCallback = null
                if (callback)
                    callback("temporary_failure")
            }
        }
    }

    Component {
        id: storeComponent

        QtObject {
            property var drafts: []

            function addDraft(draft) {
                drafts = drafts.concat([draft])
                return draft
            }
        }
    }

    Component {
        id: pageComponent

        CreatePage {
            width: root.width
            height: root.height
        }
    }

    Component {
        id: spyComponent

        SignalSpy {
            signalName: "requestInspect"
        }
    }

    TestCase {
        name: "CreatePage"
        when: windowShown

        function createFixture() {
            const backend = createTemporaryObject(backendComponent, root)
            const runtime = createTemporaryObject(runtimeComponent, root)
            const store = createTemporaryObject(storeComponent, root)
            const page = createTemporaryObject(pageComponent, root, {
                backend: backend,
                runtime: runtime,
                store: store
            })
            verify(page, "Component exists")

            page.setPattern("fixed")
            findChild(page, "tokenDefinitionTargetField").text = "a".repeat(64)
            findChild(page, "tokenHoldingTargetField").text = "b".repeat(64)
            page.step = 2

            const prepareButton = findChild(page, "tokenPrepareButton")
            verify(prepareButton, "Object exists")
            tryCompare(prepareButton, "enabled", true)
            return { backend, runtime, store, page, prepareButton }
        }

        // A screen reader names the text box that takes focus, not only its wrapper.
        function test_fieldsNameTheTextBoxThatTakesFocus() {
            const page = createFixture().page
            const names = {
                "tokenNameField": "Token definition name",
                "tokenSupplyField": page.supplyLabel,
                "tokenExternalAuthorityField": "External mint authority account ID",
                "tokenMetadataUriField": "Metadata URI",
                "tokenCreatorsField": "Metadata creators string",
                "tokenDefinitionTargetField": "Definition target account ID",
                "tokenHoldingTargetField": "Initial fungible holding target account ID",
                "tokenMetadataTargetField": "Metadata target account ID"
            }
            for (const objectName in names) {
                const field = findChild(page, objectName)
                verify(field, objectName)
                compare(field.textInput.Accessible.name, names[objectName], objectName)
            }
            const supply = findChild(page, "tokenSupplyField")
            verify(supply.textInput.Accessible.description.indexOf("Raw u128 value") === 0)
        }

        function test_rapidActivationsCreateOneSubmission() {
            const fixture = createFixture()

            mouseClick(fixture.prepareButton)
            tryCompare(fixture.page, "submitting", true)
            compare(fixture.backend.createCalls, 1)

            mouseClick(fixture.prepareButton)
            tryCompare(fixture.prepareButton, "enabled", false)
            compare(fixture.backend.createCalls, 1)

            fixture.runtime.finishSuccess()
            tryCompare(fixture.page, "prepared", true)
            tryCompare(fixture.page, "canSubmit", false)
            compare(fixture.store.drafts.length, 1)

            fixture.page.prepareDefinition()
            compare(fixture.backend.createCalls, 1)
        }

        function test_navigationAndEditsKeepOneInFlightRequest() {
            const fixture = createFixture()
            const originalDefinitionId = findChild(fixture.page, "tokenDefinitionTargetField").text

            mouseClick(fixture.prepareButton)
            tryCompare(fixture.page, "submitting", true)
            fixture.page.visible = false
            fixture.page.visible = true
            tryCompare(fixture.page, "submitting", true)

            findChild(fixture.page, "tokenDefinitionTargetField").text = "c".repeat(64)
            mouseClick(fixture.prepareButton)
            compare(fixture.backend.createCalls, 1)

            fixture.runtime.finishSuccess()
            tryCompare(fixture.page, "prepared", true)
            compare(fixture.store.drafts.length, 1)
            compare(fixture.store.drafts[0].id, originalDefinitionId)
        }

        // Open in Inspect names the definition the submission created.
        function test_openInInspectNamesTheSubmittedDefinition() {
            const fixture = createFixture()
            const definitionId = findChild(fixture.page, "tokenDefinitionTargetField").text
            mouseClick(fixture.prepareButton)
            fixture.runtime.finishSuccess()
            tryCompare(fixture.page, "prepared", true)

            const inspect = findChild(fixture.page, "tokenInspectButton")
            tryCompare(inspect, "visible", true)
            const spy = createTemporaryObject(spyComponent, root, { target: fixture.page })
            inspect.clicked()
            compare(spy.count, 1)
            compare(spy.signalArguments[0][0], definitionId)
        }

        function test_failureClearsLockForRetry() {
            const fixture = createFixture()

            mouseClick(fixture.prepareButton)
            tryCompare(fixture.page, "submitting", true)
            fixture.runtime.finishFailure()
            tryCompare(fixture.page, "submitting", false)
            tryCompare(fixture.page, "canSubmit", true)
            compare(fixture.store.drafts.length, 0)

            mouseClick(fixture.prepareButton)
            tryCompare(fixture.page, "submitting", true)
            compare(fixture.backend.createCalls, 2)
            fixture.runtime.finishSuccess()
            tryCompare(fixture.page, "prepared", true)
            compare(fixture.store.drafts.length, 1)
        }

        function test_createAnotherStartsOverAfterSubmission() {
            const fixture = createFixture()
            const createAnother = findChild(fixture.page, "tokenCreateAnotherButton")
            verify(createAnother, "Object exists")
            verify(!createAnother.visible)

            mouseClick(fixture.prepareButton)
            fixture.runtime.finishSuccess()
            tryCompare(fixture.page, "prepared", true)
            tryCompare(createAnother, "visible", true)
            verify(!findChild(fixture.page, "tokenBackToAccountsButton").enabled)

            mouseClick(createAnother)

            compare(fixture.page.prepared, false)
            compare(fixture.page.step, 0)
            compare(findChild(fixture.page, "tokenDefinitionTargetField").text, "")
            compare(findChild(fixture.page, "tokenHoldingTargetField").text, "")
            compare(findChild(fixture.page, "tokenNameField").text, "Fixed supply token")

            findChild(fixture.page, "tokenDefinitionTargetField").text = "c".repeat(64)
            findChild(fixture.page, "tokenHoldingTargetField").text = "d".repeat(64)
            fixture.page.step = 2
            tryCompare(fixture.prepareButton, "enabled", true)
            mouseClick(fixture.prepareButton)
            compare(fixture.backend.createCalls, 2)
            fixture.runtime.finishSuccess()
            tryCompare(fixture.page, "prepared", true)
            compare(fixture.store.drafts.length, 2)
        }

        function test_waitsForWalletSynchronizationBeforeSubmit() {
            const fixture = createFixture()
            fixture.backend.syncStatus = "syncing"
            fixture.backend.initialSync = true
            tryCompare(fixture.page, "walletReady", false)
            tryCompare(fixture.prepareButton, "enabled", false)
            compare(fixture.backend.createCalls, 0)

            fixture.backend.syncStatus = "ready"
            fixture.backend.initialSync = false
            tryCompare(fixture.page, "walletReady", true)
            tryCompare(fixture.prepareButton, "enabled", true)
            mouseClick(fixture.prepareButton)
            compare(fixture.backend.createCalls, 1)
            fixture.runtime.finishFailure()
        }
    }
}
