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
            property var nftArgs: null

            function createFungible(_definitionId, _holdingId, _name, _supply, _authority) {
                ++createCalls
                return ({})
            }

            function createNft(definitionId, masterId, name, supply, standard, uri, creators) {
                ++createCalls
                nftArgs = [definitionId, masterId, name, supply, standard, uri, creators]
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

            function finishWith(result) {
                const callback = successCallback
                successCallback = null
                failureCallback = null
                if (callback)
                    callback(result)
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

        function createFixture(pattern) {
            const backend = createTemporaryObject(backendComponent, root)
            const runtime = createTemporaryObject(runtimeComponent, root)
            const store = createTemporaryObject(storeComponent, root)
            const page = createTemporaryObject(pageComponent, root, {
                backend: backend,
                runtime: runtime,
                store: store
            })
            verify(page, "Component exists")

            page.setPattern(pattern || "fixed")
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
                "tokenHoldingTargetField": "Initial fungible holding target account ID"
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
            compare(spy.signalArguments[0][1], "fungible")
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

        function test_nftCreatesThroughTheNftProgramWithoutAMetadataAccount() {
            const fixture = createFixture("nft")
            compare(fixture.page.instructionName, "createNft")
            compare(fixture.page.targetCount, 2)
            verify(!findChild(fixture.page, "tokenMetadataTargetField"))
            verify(!findChild(fixture.page, "tokenMetadataCheckBox"))

            mouseClick(fixture.prepareButton)
            compare(fixture.backend.createCalls, 1)
            compare(fixture.backend.nftArgs.slice(0, 5),
                    ["a".repeat(64), "b".repeat(64), "NFT collection", "64", "expanded"])

            fixture.runtime.finishSuccess()
            tryCompare(fixture.page, "prepared", true)
            const draft = fixture.store.drafts[0]
            compare(draft.type, "nonFungible")
            compare(draft.instruction, "createNft")
            compare(draft.masterHolding, "b".repeat(64))
            compare(draft.metadataId, "")
            compare(draft.metadata.standard, "Expanded")
            compare(draft.holding.role, "nftMaster")
        }

        // Continue and submit wait for what the programs accept: a name of 1 to 64 UTF-8
        // bytes, a positive NFT supply, and NFT metadata of at most 256 bytes each.
        function test_fieldsWithinTheProgramsLimits() {
            const fixture = createFixture("nft")
            const page = fixture.page
            const name = findChild(page, "tokenNameField")
            const supply = findChild(page, "tokenSupplyField")
            const uri = findChild(page, "tokenMetadataUriField")
            const creators = findChild(page, "tokenCreatorsField")
            verify(page.canContinue)

            supply.text = "0"
            verify(!page.validSupply)
            verify(findChild(page, "tokenSupplyFormField").error.indexOf("at least 1") !== -1)
            tryCompare(fixture.prepareButton, "enabled", false)
            supply.text = "1"
            verify(page.canContinue)

            name.text = ""
            verify(!page.canContinue)
            verify(!page.validName)
            verify(findChild(page, "tokenNameFormField").error.indexOf("1 to 64 bytes") !== -1)
            name.text = "x".repeat(64)
            verify(page.canContinue)
            name.text = "é".repeat(33)  // 66 bytes in 33 characters
            verify(!page.validName)
            name.text = "😀".repeat(16)  // 64 bytes
            verify(page.validName)

            uri.text = "u".repeat(257)
            verify(!page.canContinue)
            verify(!page.validUri)
            uri.text = "u".repeat(256)
            creators.text = "c".repeat(257)
            verify(!page.canContinue)
            verify(!page.validCreators)
            creators.text = "c".repeat(256)
            verify(page.canContinue)
            mouseClick(fixture.prepareButton)
            compare(fixture.backend.createCalls, 1)
            fixture.runtime.finishFailure()
        }

        // A fungible token may start with no supply; its metadata limits don't apply.
        function test_fungibleAcceptsZeroSupplyAndIgnoresMetadata() {
            const fixture = createFixture()
            findChild(fixture.page, "tokenSupplyField").text = "0"
            findChild(fixture.page, "tokenMetadataUriField").text = "u".repeat(300)
            verify(fixture.page.canContinue)
            findChild(fixture.page, "tokenNameField").text = "x".repeat(65)
            verify(!fixture.page.canContinue)
        }

        function test_refusalShowsTheWalletsReason() {
            const fixture = createFixture("nft")
            mouseClick(fixture.prepareButton)
            fixture.runtime.finishWith({
                status: "error",
                error: "transaction_refused",
                reason: "wallet FFI error 26"
            })
            tryCompare(fixture.page, "submitting", false)
            verify(fixture.page.errorMessage.indexOf("wallet FFI error 26") !== -1,
                   fixture.page.errorMessage)
            compare(fixture.store.drafts.length, 0)

            mouseClick(fixture.prepareButton)
            fixture.runtime.finishWith({ status: "error", error: "account_not_empty" })
            tryCompare(fixture.page, "submitting", false)
            verify(fixture.page.errorMessage.indexOf("fresh wallet accounts") !== -1,
                   fixture.page.errorMessage)
        }

        function test_examplesOfferNoMetadataBackedFungible() {
            const fixture = createFixture()
            verify(findChild(fixture.page, "tokenNftTemplate"))
            verify(!findChild(fixture.page, "tokenMetadataTemplate"))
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
