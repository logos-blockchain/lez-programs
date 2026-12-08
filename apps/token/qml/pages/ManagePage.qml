pragma ComponentBehavior: Bound

import QtQuick 2.15
import QtQuick.Controls
import QtQuick.Layouts 1.15

import Logos.Theme
import Logos.Controls
import Logos.Layouts

import "../components"

Item {
    id: root

    objectName: "tokenManagePage"

    property var store: null
    property var backend: null
    property var runtime: null
    property string query: ""
    property string typeFilter: "all"
    property string selectedId: ""
    // With selectedId, the selected row: an address can hold a Token and an NFT definition.
    property string selectedType: ""
    property bool loading: false
    property string loadError: ""
    // Programs whose configuration is invalid: the list leaves their assets out.
    property string loadWarning: ""
    property int refreshSerial: 0

    readonly property var definitions: store ? store.allDefinitions : []
    readonly property var filteredDefinitions: root.filterDefinitions()
    readonly property var selectedDefinition: store && selectedId.length > 0 ? store.findDefinition(selectedId, selectedType) : null
    readonly property bool walletReady: root.backend !== null
        && root.backend.isWalletOpen
        && root.backend.initialSync !== true
    readonly property bool hasSelection: selectedDefinition !== null
    readonly property bool selectedIsFungible: hasSelection && selectedDefinition.type === "fungible"
    readonly property bool selectedIsNft: hasSelection && selectedDefinition.type === "nonFungible"

    function filterDefinitions() {
        var matches = store ? store.visibleDefinitions(query) : [];
        if (typeFilter === "all")
            return matches;

        var typed = [];
        for (var index = 0; index < matches.length; ++index) {
            if (matches[index].type === typeFilter)
                typed.push(matches[index]);
        }
        return typed;
    }

    // Shows one definition's details, clearing any search or filter that hides it.
    function inspect(id, type) {
        searchField.text = "";
        root.typeFilter = "all";
        root.select({ id: id, type: type });
        root.ensureSelection();
        workbench.detailOpen = true;
    }

    function ensureSelection() {
        if (!store)
            return;

        var matches = filteredDefinitions;
        if (matches.length === 0) {
            select(null);
            return;
        }

        var selectedIdentity = store.canonicalIdentifier(selectedId);
        for (var index = 0; index < matches.length; ++index) {
            if (selectedType.length > 0 && matches[index].type !== selectedType)
                continue;
            if (matches[index].id === selectedId
                    || (selectedIdentity && store.definitionIdentity(matches[index]) === selectedIdentity)) {
                select(matches[index]);
                return;
            }
        }

        if (selectedId.length === 0 && typeFilter === "all" && query.length === 0) {
            var featured = store.findDefinition("3sG2zN3fAXBvs9mdgFHFiJFSFiwiYyaR5HUA3gZZTSXt");
            if (featured) {
                select(featured);
                return;
            }
        }

        select(matches[0]);
    }

    function select(definition) {
        selectedId = definition ? definition.id : "";
        selectedType = definition ? String(definition.type || "") : "";
    }

    function isSelected(definition) {
        return selectedId === definition.id && selectedType === String(definition.type || "");
    }

    function valueOrDash(value) {
        if (value === null || value === undefined || value === "")
            return "—";
        return String(value);
    }

    function sourceLabel(definition) {
        if (!definition)
            return "";
        if (definition.source === "pending")
            return qsTr("Pending transaction");
        if (definition.source === "network")
            return qsTr("Network");
        if (definition.source === "draft")
            return qsTr("Draft");
        return qsTr("Example");
    }

    function authorityTitle(definition) {
        if (!definition)
            return "—";
        if (definition.type === "nonFungible")
            return qsTr("Master holding");
        if (definition.authorityMode === "external")
            return qsTr("External authority");
        if (definition.authorityMode === "self")
            return qsTr("Self authority");
        if (definition.authorityMode === "renounced")
            return qsTr("Authority revoked");
        return qsTr("Fixed supply");
    }

    function authorityDescription(definition) {
        if (!definition)
            return "";
        if (definition.type === "nonFungible")
            return qsTr("Printing is controlled by the NFT master holding, not a definition authority.");
        if (definition.authorityMode === "external")
            return qsTr("A separate account can sign future fungible mints.");
        if (definition.authorityMode === "self")
            return qsTr("The definition account is the mint authority.");
        if (definition.authorityMode === "renounced")
            return qsTr("No mint authority is stored; the supply cannot be increased.");
        return qsTr("No mint authority is stored; the supply cannot be increased.");
    }

    function refreshLiveDefinitions() {
        if (!root.store)
            return;

        if (!root.backend || !root.backend.isWalletOpen || !root.runtime) {
            root.loading = false;
            root.loadError = "";
            root.loadWarning = "";
            if (root.store.clearLiveDefinitions)
                root.store.clearLiveDefinitions();
            root.ensureSelection();
            return;
        }
        if (!root.walletReady) {
            root.loading = false;
            return;
        }

        var requestSerial = ++root.refreshSerial;
        root.loading = true;
        root.loadError = "";
        root.runtime.watch(root.backend.walletDefinitions(), function(result) {
            if (requestSerial !== root.refreshSerial)
                return;
            if (!result || result.status !== "ok") {
                root.failLiveDefinitions(result && result.error ? result.error : "unknown_error");
                return;
            }
            root.loading = false;
            root.loadWarning = root.unavailableMessage(result.unavailable || []);
            root.store.setLiveDefinitions(result.definitions || []);
            root.ensureSelection();
        }, function(error) {
            if (requestSerial !== root.refreshSerial)
                return;
            root.failLiveDefinitions(error);
        });
    }

    function unavailableMessage(unavailable) {
        var programs = [];
        for (var index = 0; index < unavailable.length; ++index)
            programs.push(String(unavailable[index].program || ""));
        if (programs.length === 0)
            return "";
        return qsTr("%1 Program configuration is invalid; its assets are not shown.")
            .arg(programs.join(" and "));
    }

    // A failed read leaves the live view unloaded: it must not read as a wallet with no tokens.
    function failLiveDefinitions(error) {
        root.loading = false;
        root.loadWarning = "";
        root.loadError = qsTr("Token accounts could not be read: %1").arg(error);
        root.store.clearLiveDefinitions();
        root.ensureSelection();
    }

    onVisibleChanged: {
        if (visible)
            root.refreshLiveDefinitions();
    }
    onBackendChanged: root.refreshLiveDefinitions()
    onRuntimeChanged: root.refreshLiveDefinitions()
    Component.onCompleted: {
        root.ensureSelection();
        root.refreshLiveDefinitions();
    }
    onStoreChanged: root.ensureSelection()
    onFilteredDefinitionsChanged: root.ensureSelection()

    Connections {
        target: root.backend
        ignoreUnknownSignals: true
        function onIsWalletOpenChanged() {
            if (root.backend && !root.backend.isWalletOpen)
                root.refreshLiveDefinitions()
        }
        // Background polls keep syncStatus at "ready"; new blocks show up as a
        // lastSyncedBlock change. callLater merges the two when both change.
        function onSyncStatusChanged() {
            if (root.walletReady && root.backend.syncStatus === "ready")
                Qt.callLater(root.refreshLiveDefinitions)
        }
        function onLastSyncedBlockChanged() {
            if (root.walletReady)
                Qt.callLater(root.refreshLiveDefinitions)
        }
    }

    Rectangle {
        anchors.fill: parent
        color: Theme.palette.background
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: Theme.spacing.small

        LogosPageHeader {
            id: pageHeader

            Layout.fillWidth: true
            Layout.leftMargin: Theme.pageMargin(root.width)
            Layout.rightMargin: Theme.pageMargin(root.width)
            Layout.topMargin: Theme.spacing.large
            title: qsTr("Inspect token definitions")
            subtitle: qsTr("View deployed token definitions and account state.")
            // On a phone the index is the page; an opened definition goes back to it.
            canGoBack: workbench.showingDetail
            onBackRequested: workbench.detailOpen = false
        }

        LogosItemLayout {
            Layout.fillWidth: true
            Layout.leftMargin: Theme.pageMargin(root.width)
            Layout.rightMargin: Theme.pageMargin(root.width)

            LogosText {
                objectName: "tokenManageStatus"
                color: root.loadError.length > 0 || root.loadWarning.length > 0 ? Theme.palette.error : Theme.palette.textTertiary
                font.pixelSize: Theme.typography.secondaryText
                wrapMode: Text.Wrap
                text: root.loadError.length > 0 ? root.loadError : root.loadWarning.length > 0 ? root.loadWarning : root.loading ? qsTr("Reading wallet token accounts…") : root.backend && root.backend.isWalletOpen && !root.walletReady ? qsTr("Waiting for wallet synchronization…") : root.walletReady ? qsTr("Live wallet view") : qsTr("Connect wallet to inspect live assets")
            }

            trailing: LogosButton {
                id: refreshDefinitionsButton

                objectName: "tokenRefreshButton"

                compact: true
                enabled: root.walletReady && !root.loading
                text: root.loading ? qsTr("Reading…") : qsTr("Refresh")
                Accessible.name: qsTr("Refresh live token definitions")
                onClicked: root.refreshLiveDefinitions()
            }
        }

        LogosListDetail {
            id: workbench

            objectName: "tokenWorkbench"
            Layout.fillWidth: true
            Layout.fillHeight: true

            list: Flickable {
                id: indexScroll

                clip: true
                contentWidth: width
                contentHeight: indexContent.implicitHeight + 2 * Theme.spacing.large
                flickableDirection: Flickable.VerticalFlick
                boundsBehavior: Flickable.StopAtBounds

                ScrollBar.vertical: LogosScrollBar {}

                ColumnLayout {
                    id: indexContent

                    readonly property real margin: Theme.spacing.large

                    width: indexScroll.width
                    y: Theme.spacing.large
                    spacing: Theme.spacing.medium

                    LogosItemLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: indexContent.margin
                        Layout.rightMargin: indexContent.margin

                        SectionTitle {
                            text: qsTr("Definition index")
                        }

                        trailing: LogosText {
                            color: Theme.palette.textTertiary
                            font.pixelSize: Theme.typography.secondaryText
                            text: qsTr("%1 shown").arg(root.filteredDefinitions.length)
                        }
                    }

                    LogosSearchBar {
                        id: searchField

                        objectName: "tokenSearchField"

                        Layout.fillWidth: true
                        Layout.leftMargin: indexContent.margin
                        Layout.rightMargin: indexContent.margin
                        Accessible.name: qsTr("Search token definitions")
                        placeholderText: qsTr("Search name or definition account")
                        onTextChanged: root.query = text
                    }

                    Flow {
                        Layout.fillWidth: true
                        Layout.leftMargin: indexContent.margin
                        Layout.rightMargin: indexContent.margin
                        spacing: Theme.spacing.small

                        FilterButton {
                            objectName: "tokenAllFilterButton"
                            Accessible.name: qsTr("Show all token definitions")
                            text: qsTr("All")
                            selected: root.typeFilter === "all"
                            onClicked: root.typeFilter = "all"
                        }

                        FilterButton {
                            objectName: "tokenFungibleFilterButton"
                            Accessible.name: qsTr("Show fungible definitions")
                            text: qsTr("Fungible")
                            selected: root.typeFilter === "fungible"
                            onClicked: root.typeFilter = "fungible"
                        }

                        FilterButton {
                            objectName: "tokenNftFilterButton"
                            Accessible.name: qsTr("Show non-fungible definitions")
                            text: qsTr("NFT")
                            selected: root.typeFilter === "nonFungible"
                            onClicked: root.typeFilter = "nonFungible"
                        }
                    }

                    ColumnLayout {
                        id: definitionList

                        Layout.fillWidth: true
                        spacing: 0

                        Repeater {
                            model: root.filteredDefinitions

                            delegate: LogosListRow {
                                id: definitionRow

                                objectName: "tokenDefinitionRow"

                                required property var modelData

                                Layout.fillWidth: true
                                title: definitionRow.modelData.name
                                subtitle: root.store ? root.store.shortAddress(definitionRow.modelData.definitionId) : definitionRow.modelData.definitionId
                                value: root.sourceLabel(definitionRow.modelData)
                                selected: root.isSelected(definitionRow.modelData)
                                showChevron: !workbench.twoPane
                                Accessible.name: qsTr("Inspect %1 definition").arg(definitionRow.modelData.name)

                                accessory: KindBadge {
                                    fungible: definitionRow.modelData.type === "fungible"
                                    text: definitionRow.modelData.type === "fungible" ? qsTr("FT") : qsTr("NFT")
                                }

                                function inspectDefinition() {
                                    root.select(definitionRow.modelData);
                                    workbench.detailOpen = true;
                                }

                                onClicked: definitionRow.inspectDefinition()
                                // The address keeps both ends. subtitleElide is new in design system f202b70:
                                // on Basecamp 0.4.0's (b632215) the row elides at the right instead of failing to load.
                                Component.onCompleted: {
                                    const elide = "subtitleElide";
                                    if (elide in definitionRow)
                                        definitionRow[elide] = Text.ElideMiddle;
                                }
                            }
                        }
                    }

                    LogosText {
                        Layout.fillWidth: true
                        Layout.leftMargin: indexContent.margin
                        Layout.rightMargin: indexContent.margin
                        visible: root.filteredDefinitions.length === 0
                        color: Theme.palette.textSecondary
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.Wrap
                        text: qsTr("No definition matches this search.")
                    }
                }
            }

            detail: Flickable {
                id: detailScroll

                clip: true
                contentWidth: width
                contentHeight: detailContent.implicitHeight + 2 * Theme.spacing.large
                flickableDirection: Flickable.VerticalFlick
                boundsBehavior: Flickable.StopAtBounds

                ScrollBar.vertical: LogosScrollBar {}

                ColumnLayout {
                    id: detailContent

                    readonly property real margin: Theme.pageMargin(detailScroll.width)

                    x: margin
                    y: Theme.spacing.large
                    width: detailScroll.width - 2 * margin
                    spacing: Theme.spacing.medium

                    LogosItemLayout {
                        id: headline

                        Layout.fillWidth: true
                        visible: root.hasSelection

                        leading: KindBadge {
                            fungible: root.selectedIsFungible
                            text: root.selectedIsFungible ? qsTr("Fungible") : qsTr("NFT collection")
                        }

                        ColumnLayout {
                            spacing: Theme.spacing.tiny

                            LogosText {
                                Layout.fillWidth: true
                                elide: Text.ElideRight
                                font.pixelSize: Theme.typography.panelTitleText
                                font.weight: Theme.typography.weightBold
                                text: root.hasSelection ? root.selectedDefinition.name : ""
                            }

                            LogosText {
                                Layout.fillWidth: true
                                color: root.hasSelection && (root.selectedDefinition.source === "pending" || root.selectedDefinition.source === "draft") ? Theme.palette.success : Theme.palette.textSecondary
                                font.pixelSize: Theme.typography.secondaryText
                                text: root.hasSelection ? root.sourceLabel(root.selectedDefinition) : ""
                            }
                        }
                    }

                    LogosText {
                        id: emptyState

                        Layout.fillWidth: true
                        visible: !root.hasSelection
                        color: Theme.palette.textSecondary
                        font.pixelSize: Theme.typography.subtitleText
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.Wrap
                        text: qsTr("Choose a definition from the index to inspect it.")
                    }

                    LogosCardGrid {
                        id: summaryGrid

                        Layout.fillWidth: true
                        visible: root.hasSelection
                        maximumColumns: 3

                        LogosStatCard {
                            label: qsTr("Stored definition")
                            value: root.selectedIsFungible ? qsTr("Fungible token") : qsTr("Non-fungible token")
                            caption: root.selectedIsFungible ? qsTr("total_supply") : qsTr("printable_supply")
                        }

                        LogosStatCard {
                            label: root.selectedIsFungible ? qsTr("Current raw supply") : qsTr("Printable supply")
                            value: !root.hasSelection ? "" : root.selectedIsFungible ? root.valueOrDash(root.selectedDefinition.rawSupply) : root.valueOrDash(root.selectedDefinition.printableCopies)
                            caption: root.selectedIsFungible ? qsTr("raw u128") : qsTr("master starts at this balance")
                            valueFontSizeMode: Text.HorizontalFit
                        }

                        LogosStatCard {
                            label: root.selectedIsNft ? qsTr("Control") : qsTr("Mint authority")
                            value: root.authorityTitle(root.selectedDefinition)
                            valueColor: root.hasSelection && root.selectedDefinition.authorityMode === "renounced" ? Theme.palette.success : Theme.palette.text
                            caption: root.hasSelection && root.selectedDefinition.metadataStandard ? qsTr("%1 metadata").arg(root.selectedDefinition.metadataStandard) : qsTr("No metadata")
                        }
                    }

                    RecordCard {
                        visible: root.hasSelection

                        SectionTitle {
                            text: qsTr("Definition record")
                        }

                        RecordField {
                            label: qsTr("DEFINITION ACCOUNT")
                            value: root.hasSelection ? root.selectedDefinition.definitionId : ""
                            mono: true
                        }

                        LogosText {
                            Layout.fillWidth: true
                            visible: root.hasSelection && !!root.selectedDefinition.definitionHex
                            color: Theme.palette.textTertiary
                            elide: Text.ElideMiddle
                            font.family: Theme.typography.mono
                            font.pixelSize: Theme.typography.secondaryText
                            text: root.hasSelection ? qsTr("hex %1").arg(root.selectedDefinition.definitionHex) : ""
                        }

                        Divider {}

                        LogosCardGrid {
                            Layout.fillWidth: true
                            maximumColumns: 2
                            balanced: false

                            RecordField {
                                visible: root.selectedIsFungible
                                label: qsTr("DISPLAYED SUPPLY")
                                value: root.hasSelection ? root.valueOrDash(root.selectedDefinition.displaySupply) : ""
                                caption: root.hasSelection ? qsTr("UI inference: %1 decimal places; not stored in this definition.").arg(root.valueOrDash(root.selectedDefinition.inferredDecimals)) : ""
                            }

                            RecordField {
                                visible: root.selectedIsNft
                                label: qsTr("NFT CREATION PATH")
                                value: root.hasSelection ? root.selectedDefinition.instruction : ""
                                mono: true
                                caption: qsTr("NFT creation stores the metadata on the definition and creates one master holding.")
                            }

                            RecordField {
                                label: qsTr("CREATION INSTRUCTION")
                                value: root.hasSelection ? root.selectedDefinition.instruction : ""
                                valueColor: Theme.palette.primarySoft
                                mono: true
                                caption: root.selectedIsFungible ? qsTr("Token Program creation.") : qsTr("NFT Program creation, with the metadata on the definition.")
                            }
                        }
                    }

                    RecordCard {
                        visible: root.hasSelection
                        tint: root.selectedIsNft ? Theme.palette.info : "transparent"

                        SectionTitle {
                            text: root.selectedIsNft ? qsTr("Master holding and print control") : qsTr("Mint authority")
                        }

                        LogosText {
                            Layout.fillWidth: true
                            color: Theme.palette.textSecondary
                            wrapMode: Text.Wrap
                            text: root.hasSelection ? root.authorityDescription(root.selectedDefinition) : ""
                        }

                        LogosText {
                            Layout.fillWidth: true
                            visible: root.hasSelection && root.selectedIsFungible && !!root.selectedDefinition.authority
                            elide: Text.ElideMiddle
                            font.family: Theme.typography.mono
                            text: root.hasSelection ? (root.selectedDefinition.authority || "") : ""
                        }

                        LogosText {
                            Layout.fillWidth: true
                            visible: root.hasSelection && root.selectedIsFungible && !!root.selectedDefinition.authorityLabel
                            color: Theme.palette.textSecondary
                            font.pixelSize: Theme.typography.secondaryText
                            wrapMode: Text.Wrap
                            text: root.hasSelection ? String(root.selectedDefinition.authorityLabel || "") : ""
                        }

                        LogosText {
                            Layout.fillWidth: true
                            visible: root.hasSelection && root.selectedIsFungible && root.selectedDefinition.authorityMode === "renounced"
                            color: Theme.palette.success
                            font.pixelSize: Theme.typography.secondaryText
                            wrapMode: Text.Wrap
                            text: root.hasSelection ? qsTr("Initial self authority: %1").arg(root.selectedDefinition.initialAuthority) : ""
                        }

                        LogosCardGrid {
                            Layout.fillWidth: true
                            visible: root.selectedIsNft
                            maximumColumns: 2
                            balanced: false

                            RecordField {
                                label: qsTr("MASTER HOLDING")
                                value: root.hasSelection ? root.valueOrDash(root.selectedDefinition.masterHolding) : ""
                                mono: true
                            }

                            RecordField {
                                label: qsTr("CURRENT MASTER PRINT BALANCE")
                                value: root.hasSelection && root.selectedDefinition.holding ? root.valueOrDash(root.selectedDefinition.holding.printBalance) : "—"
                                valueColor: Theme.palette.info
                            }
                        }

                        LogosText {
                            Layout.fillWidth: true
                            visible: root.selectedIsNft
                            color: Theme.palette.info
                            font.pixelSize: Theme.typography.secondaryText
                            wrapMode: Text.Wrap
                            text: qsTr("A print requires master balance greater than 1 and leaves one master unit reserved. Printed copies do not restore print capacity when burned.")
                        }
                    }

                    RecordCard {
                        visible: root.hasSelection

                        SectionTitle {
                            text: root.selectedIsNft ? qsTr("Observed NFT holdings") : qsTr("Observed token holdings")
                        }

                        LogosText {
                            Layout.fillWidth: true
                            color: Theme.palette.textSecondary
                            font.pixelSize: Theme.typography.secondaryText
                            wrapMode: Text.Wrap
                            text: root.hasSelection && root.selectedDefinition.source === "pending" ? qsTr("Transaction accepted; refresh after the account state is indexed.") : qsTr("Balances and ownership reflect the selected network state.")
                        }

                        Repeater {
                            model: root.hasSelection && root.selectedDefinition.holdings ? root.selectedDefinition.holdings : []

                            delegate: Rectangle {
                                id: holdingRow

                                required property var modelData
                                readonly property bool master: holdingRow.modelData.role === "nftMaster"

                                Layout.fillWidth: true
                                implicitHeight: holdingLayout.implicitHeight + 2 * Theme.spacing.small
                                radius: Theme.spacing.radiusLarge
                                color: holdingRow.master ? Theme.colors.getColor(Theme.palette.info, 0.08) : Theme.palette.backgroundTertiary
                                border.color: holdingRow.master ? Theme.colors.getColor(Theme.palette.info, 0.4) : Theme.palette.borderSubtle
                                border.width: Theme.size.borderWidth

                                LogosItemLayout {
                                    id: holdingLayout

                                    anchors.left: parent.left
                                    anchors.right: parent.right
                                    anchors.verticalCenter: parent.verticalCenter
                                    anchors.margins: Theme.spacing.small

                                    RecordField {
                                        value: holdingRow.modelData.id
                                        mono: true
                                        caption: holdingRow.master ? qsTr("NFT master holding") : holdingRow.modelData.role === "nftPrintedCopy" ? (holdingRow.modelData.owned ? qsTr("Printed copy · owned") : qsTr("Printed copy · unowned")) : qsTr("%1 · %2").arg(holdingRow.modelData.wallet).arg(holdingRow.modelData.role)
                                    }

                                    meta: [
                                        RecordField {
                                            Layout.fillWidth: false
                                            value: holdingRow.modelData.printBalance !== undefined ? root.valueOrDash(holdingRow.modelData.printBalance) : holdingRow.modelData.rawBalance !== undefined ? root.valueOrDash(holdingRow.modelData.rawBalance) : ""
                                            valueColor: holdingRow.modelData.printBalance !== undefined ? Theme.palette.info : Theme.palette.text
                                            mono: true
                                            caption: holdingRow.modelData.printBalance !== undefined ? qsTr("print balance") : holdingRow.modelData.displayBalance !== undefined ? root.valueOrDash(holdingRow.modelData.displayBalance) : ""
                                        }
                                    ]
                                }
                            }
                        }

                        LogosText {
                            Layout.fillWidth: true
                            visible: root.hasSelection && (!root.selectedDefinition.holdings || root.selectedDefinition.holdings.length === 0)
                            elide: Text.ElideMiddle
                            font.family: Theme.typography.mono
                            text: root.hasSelection ? root.valueOrDash(root.selectedDefinition.holdingId) : ""
                        }
                    }

                    RecordCard {
                        visible: root.selectedIsNft

                        LogosItemLayout {
                            Layout.fillWidth: true

                            SectionTitle {
                                text: qsTr("Metadata")
                            }

                            trailing: LogosBadge {
                                text: root.hasSelection ? root.valueOrDash(root.selectedDefinition.metadataStandard) : ""
                            }
                        }

                        LogosText {
                            Layout.fillWidth: true
                            visible: root.hasSelection && !!root.selectedDefinition.description
                            color: Theme.palette.textSecondary
                            wrapMode: Text.Wrap
                            text: root.hasSelection ? (root.selectedDefinition.description || "") : ""
                        }

                        Divider {}

                        RecordField {
                            label: qsTr("URI")
                        }

                        LogosText {
                            Layout.fillWidth: true
                            font.family: Theme.typography.mono
                            font.pixelSize: Theme.typography.secondaryText
                            wrapMode: Text.WrapAnywhere
                            text: root.hasSelection ? root.valueOrDash(root.selectedDefinition.metadataUri) : ""
                        }

                        RecordField {
                            label: qsTr("CREATORS")
                        }

                        LogosText {
                            Layout.fillWidth: true
                            wrapMode: Text.WrapAnywhere
                            text: root.hasSelection ? root.valueOrDash(root.selectedDefinition.creators) : ""
                        }

                        LogosText {
                            Layout.fillWidth: true
                            color: Theme.palette.textSecondary
                            font.pixelSize: Theme.typography.secondaryText
                            wrapMode: Text.Wrap
                            text: qsTr("Stored on the NFT definition. The NFT Program does not validate URI content or metadata schema.")
                        }
                    }

                    LogosNotice {
                        Layout.fillWidth: true
                        shown: root.selectedIsFungible
                        message: qsTr("Token Program definitions carry no metadata. NFT definitions store theirs on the definition.")
                    }

                    LogosNotice {
                        Layout.fillWidth: true
                        shown: root.hasSelection
                        message: root.selectedIsFungible ? qsTr("The Token Program stores the name, raw supply and an optional mint authority. Decimals, symbol, image, royalties, collection, and metadata are not definition settings.") : qsTr("The NFT Program stores the name, printable supply and metadata (standard, URI, creators). It has no mint authority or configurable royalty, collection, image, or mutable-metadata setting.")
                    }
                }
            }
        }
    }
}
