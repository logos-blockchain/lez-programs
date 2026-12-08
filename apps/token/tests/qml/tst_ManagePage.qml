pragma ComponentBehavior: Bound

import QtQuick
import QtTest

import "../../qml/pages"
import "../../qml/state"

Item {
    id: root

    width: 1200
    height: 900

    Component {
        id: backendComponent

        QtObject {
            property bool isWalletOpen: true
            property string syncStatus: "ready"
            property int lastSyncedBlock: 0
            property bool initialSync: false
            property var liveDefinitions: []
            property string definitionsError: ""
            property int walletDefinitionsCalls: 0

            function walletDefinitions() {
                ++walletDefinitionsCalls
                if (definitionsError.length > 0)
                    return { status: "error", error: definitionsError }
                return { status: "ok", definitions: liveDefinitions }
            }
        }
    }

    Component {
        id: runtimeComponent

        QtObject {
            property int watchCalls: 0

            function watch(result, success, _failure) {
                ++watchCalls
                success(result)
            }
        }
    }

    Component {
        id: storeComponent

        TokenStore {}
    }

    Component {
        id: pageComponent

        ManagePage {
            width: root.width
            height: root.height
        }
    }

    TestCase {
        name: "ManagePage"
        when: windowShown

        readonly property string tokenA: "1".repeat(32)
        readonly property string tokenBHex: "7b464ff9dd0d3bc07f7e2e0b0667ccd066d85ad12be4c79fc55687a863910aa6"
        readonly property string tokenB: "9JDLE5Qr8dXKBstucN5sZi5tCCYy7SnfCEKax77JZTd7"

        function record(id, name, source) {
            return {
                id: id,
                definitionId: id,
                name: name,
                type: "fungible",
                instruction: "createFungible",
                authority: "",
                holdings: [],
                source: source
            }
        }

        function createFixture() {
            const backend = createTemporaryObject(backendComponent, root)
            const runtime = createTemporaryObject(runtimeComponent, root)
            const store = createTemporaryObject(storeComponent, root)
            const page = createTemporaryObject(pageComponent, root, {
                backend: backend,
                runtime: runtime,
                store: store
            })
            verify(backend && runtime && store && page)
            return { backend, runtime, store, page }
        }

        // Open in Inspect: the submitted definition, with its details open, even
        // when the search or the filter hid it.
        function test_inspectOpensTheDefinitionsDetails() {
            const fixture = createFixture()
            fixture.store.setLiveDefinitions([record(tokenA, "Token A", "network")])
            const pending = record(tokenBHex, "Token B", "pending")
            pending.type = "nonFungible"
            fixture.store.addDraft(pending)
            findChild(fixture.page, "tokenSearchField").text = "Token A"
            fixture.page.typeFilter = "fungible"
            const workbench = findChild(fixture.page, "tokenWorkbench")
            verify(workbench)
            workbench.detailOpen = false

            fixture.page.inspect(tokenBHex)
            compare(fixture.page.selectedId, tokenBHex)
            compare(fixture.page.selectedDefinition.name, "Token B")
            compare(fixture.page.query, "")
            compare(fixture.page.typeFilter, "all")
            verify(workbench.detailOpen)
        }

        function test_selectedPendingTokenStaysSelectedAfterConfirmation() {
            const fixture = createFixture()
            fixture.store.setLiveDefinitions([record(tokenA, "Token A", "network")])
            const pending = record(tokenBHex, "Token B", "pending")
            pending.transactionId = "transaction-1"
            fixture.store.addDraft(pending)
            fixture.page.selectedId = tokenBHex
            compare(fixture.page.selectedDefinition.name, "Token B")

            fixture.store.setLiveDefinitions([
                record(tokenA, "Token A", "network"),
                record(tokenB, "Token B", "network")
            ])

            compare(fixture.page.selectedDefinition.name, "Token B")
            compare(fixture.page.selectedId, tokenB)
            compare(fixture.page.selectedDefinition.source, "network")
            compare(fixture.page.selectedDefinition.transactionId, "transaction-1")
            compare(fixture.store.allDefinitions.length, 2)
        }

        function test_distinctTokensKeepTheirSelectionOnRefresh() {
            const fixture = createFixture()
            fixture.store.setLiveDefinitions([
                record(tokenB, "Same name", "network"),
                record(tokenA, "Same name", "network")
            ])
            fixture.page.selectedId = tokenB

            fixture.store.setLiveDefinitions([
                record(tokenA, "Same name", "network"),
                record(tokenB, "Same name", "network")
            ])

            compare(fixture.store.allDefinitions.length, 2)
            compare(fixture.page.selectedId, tokenB)
            compare(fixture.page.selectedDefinition.id, tokenB)
        }

        function test_removedTokenSelectsRemainingToken() {
            const fixture = createFixture()
            fixture.store.setLiveDefinitions([
                record(tokenA, "Token A", "network"),
                record(tokenB, "Token B", "network")
            ])
            fixture.page.selectedId = tokenB

            fixture.store.setLiveDefinitions([record(tokenA, "Token A", "network")])

            compare(fixture.page.selectedId, tokenA)
            compare(fixture.page.selectedDefinition.id, tokenA)

            fixture.store.setLiveDefinitions([])

            compare(fixture.page.selectedId, "")
            compare(fixture.page.selectedDefinition, null)
        }

        function test_refreshesAfterWalletSyncWithoutReconnect() {
            const fixture = createFixture()
            const definitionHex = "00".repeat(32)
            const definitionBase58 = "1".repeat(32)

            fixture.store.setLiveDefinitions([])
            fixture.store.addDraft({
                id: definitionHex,
                definitionId: definitionHex,
                name: "Pending",
                type: "fungible",
                instruction: "new_fungible_definition",
                authority: "",
                holdings: [],
                source: "pending",
                transactionId: "transaction-1"
            })
            compare(fixture.store.allDefinitions.length, 1)

            const initialWatchCalls = fixture.runtime.watchCalls
            fixture.backend.liveDefinitions = [{
                id: definitionBase58,
                definitionId: definitionBase58,
                name: "Confirmed",
                type: "fungible",
                instruction: "new_fungible_definition",
                authority: "",
                holdings: [],
                source: "network"
            }]
            fixture.backend.syncStatus = "syncing"
            wait(20)
            compare(fixture.runtime.watchCalls, initialWatchCalls)

            fixture.backend.syncStatus = "ready"
            tryVerify(function() {
                return fixture.store.allDefinitions.length === 1
                    && fixture.store.allDefinitions[0].source === "network"
            })
            compare(fixture.store.allDefinitions[0].id, definitionBase58)
            compare(fixture.runtime.watchCalls, initialWatchCalls + 1)
        }

        function test_failedReadIsNotAnEmptyWallet() {
            const fixture = createFixture()
            fixture.backend.liveDefinitions = [record(tokenA, "Token A", "network")]
            fixture.page.refreshLiveDefinitions()
            verify(fixture.store.liveDefinitionsLoaded)
            compare(fixture.page.loadError, "")

            fixture.backend.definitionsError = "backend_error"
            fixture.page.refreshLiveDefinitions()

            verify(!fixture.store.liveDefinitionsLoaded)
            compare(fixture.store.liveDefinitions.length, 0)
            verify(fixture.page.loadError.indexOf("backend_error") >= 0)
            verify(!fixture.page.loading)

            fixture.backend.definitionsError = ""
            fixture.page.refreshLiveDefinitions()

            verify(fixture.store.liveDefinitionsLoaded)
            compare(fixture.page.loadError, "")
            compare(fixture.store.liveDefinitions.length, 1)
        }

        // The page loads on every design system scripts/test-apps.sh runs, and a row keeps both
        // ends of its address where the design system's LogosListRow can elide in the middle.
        function test_definitionRowElidesItsAddressInTheMiddle() {
            const fixture = createFixture()
            fixture.store.setLiveDefinitions([record(tokenB, "Token B", "network")])
            const row = findChild(fixture.page, "tokenDefinitionRow")
            verify(row)
            compare(row.title, "Token B")
            if ("subtitleElide" in row)
                compare(row["subtitleElide"], Text.ElideMiddle)
        }

        function test_refreshesOnceWhenBackgroundPollSyncsNewBlocks() {
            const fixture = createFixture()
            const initialWatchCalls = fixture.runtime.watchCalls

            fixture.backend.lastSyncedBlock = 8
            tryCompare(fixture.runtime, "watchCalls", initialWatchCalls + 1)

            // A sync that also changes the status reads the definitions once.
            fixture.backend.syncStatus = "error"
            fixture.backend.lastSyncedBlock = 9
            fixture.backend.syncStatus = "ready"
            tryCompare(fixture.runtime, "watchCalls", initialWatchCalls + 2)
            wait(20)
            compare(fixture.runtime.watchCalls, initialWatchCalls + 2)
        }
    }
}
