pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

import Logos.Theme
import Logos.Controls
import Logos.Layouts

import "../components"

Item {
    id: root

    objectName: "tokenCreatePage"

    property var store: null
    property var backend: null
    property var runtime: null
    property int tokenKind: 0
    property int authorityMode: 0
    property int metadataStandard: 0
    property int step: 0
    property bool prepared: false
    property string preparedMessage: ""
    property string errorMessage: ""
    property bool submitting: false
    property bool accountBusy: false
    property int submissionSerial: 0

    // The definition the last submission created, for Open in Inspect.
    property string submittedDefinitionId: ""
    property string submittedDefinitionType: ""

    signal requestInspect(string definitionId, string definitionType)

    onVisibleChanged: {
        if (visible && !root.submitting && !root.prepared) {
            step = 0;
            prepared = false;
            preparedMessage = "";
            errorMessage = "";
            submitting = false;
            scroll.contentY = 0;
        }
    }

    readonly property bool isFungible: tokenKind === 0
    // The NFT Program stores metadata on the definition; fungible tokens have none.
    readonly property bool hasMetadata: !isFungible
    readonly property string maximumU128: "340282366920938463463374607431768211455"
    readonly property string instructionName: isFungible ? "createFungible" : "createNft"
    readonly property string supplyLabel: isFungible ? qsTr("Initial raw supply") : qsTr("Printable supply")
    readonly property string supplyValue: supplyField.text.length > 0 ? supplyField.text : qsTr("Not set")
    readonly property string authorityValue: !isFungible ? qsTr("Master holding controls printing") : authorityMode === 0 ? qsTr("Fixed supply") : authorityMode === 1 ? qsTr("Definition account") : externalAuthorityField.text.length > 0 ? externalAuthorityField.text : qsTr("External account required")
    // The programs' limits, checked again when the plan is built: a name of 1 to 64 UTF-8
    // bytes, NFT metadata strings of at most 256, and a printable supply above zero.
    readonly property int maximumNameBytes: 64
    readonly property int maximumMetadataBytes: 256
    readonly property bool validName: utf8Length(nameField.text) >= 1 && utf8Length(nameField.text) <= maximumNameBytes
    readonly property bool zeroNftSupply: !isFungible && /^0+$/.test(supplyField.text)
    readonly property bool validSupply: isUnsignedU128(supplyField.text) && !zeroNftSupply
    readonly property bool validUri: isFungible || utf8Length(metadataUriField.text) <= maximumMetadataBytes
    readonly property bool validCreators: isFungible || utf8Length(creatorsField.text) <= maximumMetadataBytes
    readonly property bool validDefinitionTarget: isAccountId(definitionTargetField.text)
    readonly property bool validHoldingTarget: isAccountId(holdingTargetField.text)
    readonly property bool validExternalAuthority: !isFungible || authorityMode !== 2 || (isAccountId(externalAuthorityField.text) && externalAuthorityField.text !== "11111111111111111111111111111111")
    readonly property bool canContinue: validName && validSupply && validExternalAuthority
                                        && validUri && validCreators
    readonly property bool canPrepare: canContinue && validDefinitionTarget && validHoldingTarget
    readonly property bool walletReady: root.backend !== null && root.backend.isWalletOpen
                                      && root.backend.initialSync !== true
    readonly property bool synchronizing: root.backend !== null
                                          && root.backend.initialSync === true
                                          && (root.backend.syncStatus === "opening"
                                              || root.backend.syncStatus === "syncing")
    readonly property bool canSubmit: canPrepare && root.walletReady
                                      && !root.submitting && !root.prepared
    readonly property int validTargetCount: (validDefinitionTarget ? 1 : 0) + (validHoldingTarget ? 1 : 0)
    readonly property int targetCount: 2

    function isUnsignedU128(value) {
        if (!/^[0-9]+$/.test(value))
            return false;

        var normalized = value.replace(/^0+(?=\d)/, "");
        if (normalized.length < maximumU128.length)
            return true;
        if (normalized.length > maximumU128.length)
            return false;
        return normalized <= maximumU128;
    }

    // Bytes in the string's UTF-8 encoding, which is what the programs limit.
    function utf8Length(value) {
        var text = String(value || "");
        var bytes = 0;
        for (var index = 0; index < text.length; ++index) {
            var code = text.charCodeAt(index);
            if (code < 0x80) {
                bytes += 1;
            } else if (code < 0x800) {
                bytes += 2;
            } else if (code >= 0xD800 && code <= 0xDBFF && index + 1 < text.length
                       && text.charCodeAt(index + 1) >= 0xDC00 && text.charCodeAt(index + 1) <= 0xDFFF) {
                bytes += 4;
                ++index;
            } else {
                bytes += 3;
            }
        }
        return bytes;
    }

    function supplyHint() {
        if (zeroNftSupply)
            return qsTr("An NFT needs a printable supply of at least 1.");
        if (!validSupply)
            return isFungible
                ? qsTr("Enter an unsigned 128-bit integer between 0 and %1.").arg(maximumU128)
                : qsTr("Enter an unsigned 128-bit integer between 1 and %1.").arg(maximumU128);
        return isFungible
            ? qsTr("Raw u128 value. Display decimals are inferred by clients, not stored here.")
            : qsTr("Units the master holds, at least 1. Each print takes one; the master keeps the last.");
    }

    function isAccountId(value) {
        return /^[0-9a-fA-F]{64}$/.test(value) || /^[1-9A-HJ-NP-Za-km-z]{32,44}$/.test(value);
    }

    function clearDraftState() {
        prepared = false;
        preparedMessage = "";
        errorMessage = "";
    }

    // After a submission: back to the settings with the token's fields kept, and the target
    // accounts cleared, since the submitted transaction used them.
    function startOver() {
        if (root.submitting)
            return;
        clearDraftState();
        definitionTargetField.text = "";
        holdingTargetField.text = "";
        step = 0;
        scroll.contentY = 0;
    }

    // A module's refusal as a sentence. transaction_refused carries the wallet's reason.
    function failureMessage(fungible, result) {
        var error = result && result.error ? String(result.error) : "unknown_error";
        if (error === "fee_payer_required")
            return qsTr("No funded public account to pay the network fee. Fund one, then pick it as the fee payer in the wallet menu.");
        if (error === "account_not_empty")
            return qsTr("A target account already holds state of this program. Use fresh wallet accounts.");
        if (error === "account_not_owned")
            return qsTr("A target account is not a public account of the connected wallet.");
        if (error === "transaction_refused" && result.reason)
            return qsTr("The wallet refused the transaction in simulation: %1").arg(result.reason);
        var program = fungible ? qsTr("Token Program") : qsTr("NFT Program");
        return qsTr("%1 rejected the request: %2").arg(program).arg(error);
    }

    function watch(result, success, failure) {
        if (root.runtime && root.runtime.watch)
            root.runtime.watch(result, success, failure);
        else if (failure)
            failure(qsTr("Runtime is not ready."));
    }

    function createTargetAccounts() {
        if (!root.walletReady || root.accountBusy)
            return;

        var fields = [definitionTargetField, holdingTargetField];

        var pendingFields = [];
        for (var index = 0; index < fields.length; ++index) {
            if (!fields[index].text)
                pendingFields.push(fields[index]);
        }

        if (pendingFields.length === 0)
            return;

        root.accountBusy = true;
        function createNext(fieldIndex) {
            if (fieldIndex >= pendingFields.length) {
                root.accountBusy = false;
                root.clearDraftState();
                return;
            }
            root.watch(root.backend.createAccountPublic(), function(accountId) {
                if (!accountId) {
                    root.accountBusy = false;
                    root.errorMessage = qsTr("Could not create a public wallet account.");
                    return;
                }
                pendingFields[fieldIndex].text = String(accountId);
                createNext(fieldIndex + 1);
            }, function(error) {
                root.accountBusy = false;
                root.errorMessage = qsTr("Could not create a public wallet account: %1").arg(error);
            });
        }
        createNext(0);
    }

    function selectTokenKind(kind) {
        tokenKind = kind;
        clearDraftState();
    }

    function setPattern(pattern) {
        clearDraftState();
        step = 0;
        externalAuthorityField.text = "";
        definitionTargetField.text = "";
        holdingTargetField.text = "";
        metadataUriField.text = "";
        creatorsField.text = "";

        if (pattern === "fixed") {
            tokenKind = 0;
            authorityMode = 0;
            metadataStandard = 0;
            nameField.text = qsTr("Fixed supply token");
            supplyField.text = "7654321";
            return;
        }

        tokenKind = 1;
        authorityMode = 0;
        metadataStandard = 1;
        nameField.text = qsTr("NFT collection");
        supplyField.text = "64";
        metadataUriField.text = "data:application/json;base64,...";
        creatorsField.text = qsTr("Master-holding creator");
    }

    function prepareDefinition() {
        if (!canSubmit)
            return;

        var request = {
            fungible: isFungible,
            hasMetadata: hasMetadata,
            definitionTargetId: String(definitionTargetField.text),
            holdingTargetId: String(holdingTargetField.text),
            name: String(nameField.text),
            supply: String(supplyField.text),
            authorityMode: authorityMode,
            externalAuthority: String(externalAuthorityField.text),
            mintAuthority: !isFungible ? "" : authorityMode === 0 ? "none" : authorityMode === 1 ? "self" : externalAuthorityField.text,
            metadataStandard: metadataStandard === 0 ? "simple" : "expanded",
            metadataStandardDisplay: metadataStandard === 0 ? "Simple" : "Expanded",
            metadataUri: String(metadataUriField.text),
            creators: String(creatorsField.text),
            instruction: instructionName
        };
        var requestSerial = ++root.submissionSerial;
        var pending;
        root.submitting = true;
        root.errorMessage = "";
        root.preparedMessage = request.fungible ? qsTr("Submitting to the Token Program…") : qsTr("Submitting to the NFT Program…");

        if (!request.fungible && root.backend) {
            pending = root.backend.createNft(
                request.definitionTargetId,
                request.holdingTargetId,
                request.name,
                request.supply,
                request.metadataStandard,
                request.metadataUri,
                request.creators);
        } else if (root.backend) {
            pending = root.backend.createFungible(
                request.definitionTargetId,
                request.holdingTargetId,
                request.name,
                request.supply,
                request.mintAuthority);
        }

        root.watch(pending, function(result) {
            if (requestSerial !== root.submissionSerial)
                return;
            root.submitting = false;
            if (!result || result.status !== "ok") {
                root.prepared = false;
                root.errorMessage = root.failureMessage(request.fungible, result);
                return;
            }

            var transactionId = String(result.transactionId || "");
            var definitionType = request.fungible ? "fungible" : "nonFungible";
            var draft = {
                id: request.definitionTargetId,
                name: request.name.length > 0 ? request.name : qsTr("Untitled definition"),
                type: definitionType,
                definitionId: request.definitionTargetId,
                holdingId: request.holdingTargetId,
                metadataId: "",
                rawSupply: request.supply,
                displaySupply: request.supply,
                inferredDecimals: "",
                authorityMode: request.fungible ? (request.authorityMode === 0 ? "fixed" : request.authorityMode === 1 ? "self" : "external") : "masterHolding",
                authority: request.fungible && request.authorityMode === 2 ? request.externalAuthority : request.authorityMode === 1 ? request.definitionTargetId : "",
                authorityLabel: request.fungible && request.authorityMode === 2 ? qsTr("External authority account") : "",
                metadataStandard: request.hasMetadata ? request.metadataStandardDisplay : "",
                metadataUri: request.hasMetadata ? request.metadataUri : "",
                creators: request.hasMetadata ? request.creators : "",
                description: request.fungible ? qsTr("Submitted to the Token Program.") : qsTr("Submitted to the NFT Program."),
                source: "pending",
                instruction: request.instruction,
                printableCopies: !request.fungible ? request.supply : "",
                masterHolding: !request.fungible ? request.holdingTargetId : "",
                transactionId: transactionId,
                definition: {
                    id: request.definitionTargetId,
                    hex: request.definitionTargetId,
                    name: request.name,
                    type: definitionType,
                    totalSupplyRaw: request.fungible ? request.supply : undefined,
                    printableSupply: !request.fungible ? request.supply : undefined,
                    mintAuthority: request.fungible && request.authorityMode === 2 ? request.externalAuthority : request.fungible && request.authorityMode === 1 ? request.definitionTargetId : undefined
                },
                holding: {
                    id: request.holdingTargetId,
                    wallet: "connected wallet",
                    role: !request.fungible ? "nftMaster" : "fungible",
                    rawBalance: request.fungible ? request.supply : undefined,
                    printBalance: !request.fungible ? request.supply : undefined
                },
                holdings: [{
                    id: request.holdingTargetId,
                    wallet: "connected wallet",
                    role: !request.fungible ? "nftMaster" : "fungible",
                    rawBalance: request.fungible ? request.supply : undefined,
                    printBalance: !request.fungible ? request.supply : undefined
                }]
            };

            if (request.hasMetadata) {
                draft.metadata = {
                    standard: request.metadataStandardDisplay,
                    uri: request.metadataUri,
                    creators: request.creators
                };
            }

            if (store && store.addDraft)
                store.addDraft(draft);
            root.submittedDefinitionId = draft.id;
            root.submittedDefinitionType = draft.type;

            root.prepared = true;
            root.preparedMessage = transactionId.length > 0
                ? qsTr("Transaction submitted · %1").arg(transactionId)
                : qsTr("Transaction submitted.");
        }, function(error) {
            root.submitting = false;
            root.prepared = false;
            root.errorMessage = qsTr("Request failed: %1").arg(error);
        });
    }

    Rectangle {
        anchors.fill: parent
        color: Theme.palette.background
    }

    LogosMenu {
        id: examplesMenu

        objectName: "tokenExamplesMenu"

        LogosMenuItem {
            objectName: "tokenFixedTemplate"
            text: qsTr("Fixed supply")
            onTriggered: root.setPattern("fixed")
        }

        LogosMenuItem {
            objectName: "tokenNftTemplate"
            text: qsTr("NFT collection")
            onTriggered: root.setPattern("nft")
        }
    }

    Flickable {
        id: scroll

        anchors.fill: parent
        clip: true
        contentWidth: width
        contentHeight: contentColumn.implicitHeight + 2 * Theme.spacing.large
        flickableDirection: Flickable.VerticalFlick
        boundsBehavior: Flickable.StopAtBounds

        ScrollBar.vertical: LogosScrollBar {}

        ColumnLayout {
            id: contentColumn

            readonly property real margin: Theme.pageMargin(scroll.width)

            width: scroll.width - 2 * margin
            x: (scroll.width - width) / 2
            y: Theme.spacing.large
            spacing: Theme.spacing.medium

            LogosText {
                Layout.fillWidth: true
                font.pixelSize: Theme.typography.pageTitleText
                font.weight: Theme.typography.weightBold
                wrapMode: Text.Wrap
                text: qsTr("Create definition")
            }

            LogosText {
                Layout.fillWidth: true
                color: Theme.palette.textSecondary
                wrapMode: Text.Wrap
                text: qsTr("Configure the token, confirm its account targets, then create the definition.")
            }

            LogosStageLane {
                id: progressRow

                Layout.fillWidth: true
                currentIndex: root.prepared ? 3 : root.step
                busy: root.submitting
                stages: [
                    LogosStage { label: qsTr("Configure") },
                    LogosStage { label: qsTr("Account targets") },
                    LogosStage { label: qsTr("Review") }
                ]
            }

            LogosCardPair {
                id: stage

                Layout.fillWidth: true

                main: LogosFrame {
                    id: mainPanel

                    padding: Theme.spacing.large
                    radius: Theme.spacing.radiusXlarge
                    backgroundColor: Theme.palette.backgroundTertiary
                    borderColor: Theme.palette.borderSubtle

                    ColumnLayout {
                        id: editor

                        width: parent.width
                        spacing: Theme.spacing.medium

                        LogosText {
                            Layout.fillWidth: true
                            font.pixelSize: Theme.typography.panelTitleText
                            font.weight: Theme.typography.weightBold
                            wrapMode: Text.Wrap
                            text: root.step === 0 ? qsTr("Token settings") : root.step === 1 ? qsTr("Account targets") : qsTr("Review definition")
                        }

                        LogosText {
                            Layout.fillWidth: true
                            color: Theme.palette.textSecondary
                            wrapMode: Text.Wrap
                            text: root.step === 0 ? qsTr("Choose the fields that define this token.") : root.step === 1 ? qsTr("These accounts are created with the token definition.") : qsTr("Review the definition before creating it.")
                        }

                        ColumnLayout {
                            id: configureView

                            Layout.fillWidth: true
                            spacing: Theme.spacing.medium
                            visible: root.step === 0

                            LogosTabBar {
                                id: kindTabs

                                Layout.fillWidth: true
                                currentIndex: root.tokenKind

                                // TabBar sets its own currentIndex on a click; a
                                // template sets the kind through the page.
                                onCurrentIndexChanged: {
                                    if (kindTabs.currentIndex !== root.tokenKind)
                                        root.selectTokenKind(kindTabs.currentIndex)
                                }

                                Connections {
                                    target: root
                                    function onTokenKindChanged() { kindTabs.currentIndex = root.tokenKind }
                                }

                                LogosTabButton {
                                    id: fungibleTab

                                    objectName: "tokenFungibleTab"

                                    readonly property bool selected: root.tokenKind === 0

                                    text: qsTr("Fungible")
                                    Accessible.name: qsTr("Create fungible token definition")
                                }

                                LogosTabButton {
                                    id: nonFungibleTab

                                    objectName: "tokenNonFungibleTab"

                                    readonly property bool selected: root.tokenKind === 1

                                    text: qsTr("Non-fungible")
                                    Accessible.name: qsTr("Create non-fungible token definition")
                                }
                            }

                            LogosText {
                                Layout.fillWidth: true
                                color: Theme.palette.textSecondary
                                wrapMode: Text.Wrap
                                text: root.isFungible ? qsTr("One initial holding receives the full raw supply.") : qsTr("The master holding receives the print rights; a printable supply of N allows N − 1 prints. Metadata is stored on the definition.")
                            }

                            Divider {}

                            SectionTitle {
                                text: qsTr("Identity")
                            }

                            LogosFormField {
                                objectName: "tokenNameFormField"

                                Layout.fillWidth: true
                                label: qsTr("Name")
                                error: root.validName ? "" : qsTr("Enter a name of 1 to %1 bytes (UTF-8).").arg(root.maximumNameBytes)

                                Field {
                                    id: nameField

                                    accessibleName: qsTr("Token definition name")
                                    objectName: "tokenNameField"
                                    placeholderText: qsTr("Name stored on the definition")
                                    text: qsTr("New token")

                                    onTextEdited: root.clearDraftState()
                                }
                            }

                            LogosFormField {
                                Layout.fillWidth: true
                                objectName: "tokenSupplyFormField"

                                label: root.supplyLabel
                                help: root.validSupply ? root.supplyHint() : ""
                                error: root.validSupply ? "" : root.supplyHint()

                                Field {
                                    id: supplyField

                                    objectName: "tokenSupplyField"
                                    inputMethodHints: Qt.ImhDigitsOnly
                                    placeholderText: qsTr("Unsigned 128-bit integer")
                                    text: "1000000"
                                    validator: RegularExpressionValidator {
                                        regularExpression: /^[0-9]*$/
                                    }

                                    onTextEdited: root.clearDraftState()
                                }
                            }

                            ColumnLayout {
                                Layout.fillWidth: true
                                visible: root.isFungible
                                spacing: Theme.spacing.medium

                                Divider {}

                                SectionTitle {
                                    text: qsTr("Mint authority")
                                }

                                LogosComboBox {
                                    id: authoritySelector

                                    objectName: "tokenAuthoritySelector"

                                    Layout.fillWidth: true
                                    Accessible.name: qsTr("Mint authority policy")
                                    currentIndex: root.authorityMode
                                    model: [qsTr("Fixed supply — no future minting"), qsTr("Self authority — definition account mints"), qsTr("External authority — another account mints")]

                                    onActivated: function(index) {
                                        root.authorityMode = index;
                                        root.clearDraftState();
                                    }
                                }

                                LogosFormField {
                                    Layout.fillWidth: true
                                    visible: root.authorityMode === 2
                                    error: externalAuthorityField.text.length > 0 && !root.validExternalAuthority ? qsTr("Enter a base58 account ID or 64-character hex account ID.") : ""

                                    Field {
                                        id: externalAuthorityField

                                        objectName: "tokenExternalAuthorityField"
                                        accessibleName: qsTr("External mint authority account ID")
                                        mono: true
                                        placeholderText: qsTr("External authority account ID")

                                        onTextEdited: root.clearDraftState()
                                    }
                                }
                            }

                            Divider {}

                            ColumnLayout {
                                Layout.fillWidth: true
                                visible: root.hasMetadata
                                spacing: Theme.spacing.tiny

                                SectionTitle {
                                    text: qsTr("Metadata")
                                }

                                LogosText {
                                    Layout.fillWidth: true
                                    color: Theme.palette.textSecondary
                                    font.pixelSize: Theme.typography.secondaryText
                                    wrapMode: Text.Wrap
                                    text: qsTr("Stored on the NFT definition")
                                }
                            }

                            ColumnLayout {
                                Layout.fillWidth: true
                                visible: root.hasMetadata
                                spacing: Theme.spacing.medium

                                LogosText {
                                    Layout.fillWidth: true
                                    color: Theme.palette.textSecondary
                                    font.pixelSize: Theme.typography.secondaryText
                                    wrapMode: Text.Wrap
                                    text: qsTr("Only the standard, URI (up to 256 bytes) and creators (up to 256 bytes) are stored. URI content is not validated by the program.")
                                }

                                LogosFormField {
                                    Layout.fillWidth: true
                                    label: qsTr("Standard")

                                    LogosComboBox {
                                        id: metadataStandardSelector

                                        currentIndex: root.metadataStandard
                                        model: [qsTr("Simple"), qsTr("Expanded")]

                                        onActivated: function(index) {
                                            root.metadataStandard = index;
                                            root.clearDraftState();
                                        }
                                    }
                                }

                                LogosFormField {
                                    Layout.fillWidth: true
                                    label: qsTr("URI")
                                    error: root.validUri ? "" : qsTr("The URI can be at most %1 bytes (UTF-8).").arg(root.maximumMetadataBytes)

                                    Field {
                                        id: metadataUriField

                                        objectName: "tokenMetadataUriField"
                                        accessibleName: qsTr("Metadata URI")
                                        placeholderText: qsTr("data:application/json;base64,... or external URI")

                                        onTextEdited: root.clearDraftState()
                                    }
                                }

                                LogosFormField {
                                    Layout.fillWidth: true
                                    label: qsTr("Creators")
                                    error: root.validCreators ? "" : qsTr("Creators can be at most %1 bytes (UTF-8).").arg(root.maximumMetadataBytes)

                                    Field {
                                        id: creatorsField

                                        objectName: "tokenCreatorsField"
                                        accessibleName: qsTr("Metadata creators string")
                                        placeholderText: qsTr("Creator account or attribution string")

                                        onTextEdited: root.clearDraftState()
                                    }
                                }
                            }

                            LogosButton {
                                id: examplesButton

                                objectName: "tokenExamplesButton"

                                compact: true
                                text: qsTr("Use template")
                                Accessible.name: qsTr("Choose a token definition template")
                                onClicked: examplesMenu.popupUnder(examplesButton)
                            }

                            LogosButton {
                                id: continueButton

                                objectName: "tokenContinueButton"

                                Layout.fillWidth: true
                                variant: LogosButton.Variant.Primary
                                Accessible.name: qsTr("Continue to account targets")
                                enabled: root.canContinue
                                text: root.canContinue ? qsTr("Continue to account targets") : qsTr("Complete required fields")
                                visible: !stage.sideBySide
                                onClicked: root.step = 1
                            }
                        }

                        ColumnLayout {
                            id: accountsView

                            Layout.fillWidth: true
                            spacing: Theme.spacing.medium
                            visible: root.step === 1

                            LogosNotice {
                                Layout.fillWidth: true
                                title: qsTr("What this definition creates")
                                message: root.isFungible ? qsTr("A definition account and an initial holding.") : qsTr("A definition account and a master holding.")
                            }

                            LogosButton {
                                id: createAccountsButton

                                objectName: "tokenCreateAccountsButton"

                                Layout.fillWidth: true
                                enabled: root.walletReady && !root.accountBusy
                                text: root.accountBusy ? qsTr("Creating fresh accounts…") : qsTr("Create fresh wallet accounts")
                                Accessible.name: qsTr("Create fresh wallet accounts for this definition")
                                onClicked: root.createTargetAccounts()
                            }

                            LogosFormField {
                                Layout.fillWidth: true
                                label: qsTr("Definition target account")
                                help: qsTr("Fresh public wallet account; accepts base58 or 64-character hex.")
                                error: definitionTargetField.text.length === 0 || root.validDefinitionTarget ? "" : qsTr("Enter a base58 account ID or 64-character hex account ID.")

                                Field {
                                    id: definitionTargetField

                                    accessibleName: qsTr("Definition target account ID")
                                    objectName: "tokenDefinitionTargetField"
                                    mono: true
                                    placeholderText: qsTr("New authorized account ID")

                                    onTextEdited: root.clearDraftState()
                                }
                            }

                            LogosFormField {
                                Layout.fillWidth: true
                                label: root.isFungible ? qsTr("Initial fungible holding target") : qsTr("NFT master holding target")
                                help: qsTr("Fresh public wallet account; receives the initial state.")
                                error: holdingTargetField.text.length === 0 || root.validHoldingTarget ? "" : qsTr("Enter a base58 account ID or 64-character hex account ID.")

                                Field {
                                    id: holdingTargetField

                                    accessibleName: root.isFungible ? qsTr("Initial fungible holding target account ID") : qsTr("NFT master holding target account ID")
                                    objectName: "tokenHoldingTargetField"
                                    mono: true
                                    placeholderText: qsTr("New authorized account ID")

                                    onTextEdited: root.clearDraftState()
                                }
                            }

                            LogosButtonRow {
                                Layout.fillWidth: true
                                leftActions: [
                                    LogosButton {
                                        id: backToConfigureButton

                                        objectName: "tokenBackToConfigureButton"

                                        Accessible.name: qsTr("Back to token settings")
                                        text: qsTr("Back")
                                        onClicked: root.step = 0
                                    }
                                ]
                                rightActions: [
                                    LogosButton {
                                        id: reviewButton

                                        objectName: "tokenReviewButton"

                                        variant: LogosButton.Variant.Primary
                                        Accessible.name: qsTr("Review token definition")
                                        enabled: root.canPrepare
                                        text: root.canPrepare ? qsTr("Review definition") : qsTr("Complete targets")
                                        onClicked: root.step = 2
                                    }
                                ]
                            }
                        }

                        ColumnLayout {
                            id: reviewView

                            Layout.fillWidth: true
                            spacing: Theme.spacing.medium
                            visible: root.step === 2

                            Rectangle {
                                Layout.fillWidth: true
                                implicitHeight: reviewContent.implicitHeight + 2 * Theme.spacing.medium
                                radius: Theme.spacing.radiusLarge
                                color: Theme.palette.backgroundInset
                                border.color: Theme.palette.borderSubtle
                                border.width: Theme.size.borderWidth

                                ColumnLayout {
                                    id: reviewContent

                                    anchors.fill: parent
                                    anchors.margins: Theme.spacing.medium
                                    spacing: Theme.spacing.small

                                    LogosItemLayout {
                                        Layout.fillWidth: true

                                        leading: KindBadge {
                                            fungible: root.isFungible
                                            text: root.isFungible ? qsTr("Fungible") : qsTr("NFT")
                                        }

                                        LogosText {
                                            elide: Text.ElideRight
                                            font.pixelSize: Theme.typography.subtitleText
                                            font.weight: Theme.typography.weightBold
                                            text: nameField.text.length > 0 ? nameField.text : qsTr("Untitled definition")
                                        }
                                    }

                                    Divider {}

                                    KeyValue {
                                        Layout.fillWidth: true
                                        label: root.supplyLabel
                                        value: root.supplyValue
                                        valueColor: root.validSupply ? Theme.palette.text : Theme.palette.error
                                    }

                                    KeyValue {
                                        Layout.fillWidth: true
                                        label: root.isFungible ? qsTr("Mint authority") : qsTr("Printing")
                                        value: root.authorityValue
                                        valueElide: Text.ElideMiddle
                                    }

                                    KeyValue {
                                        Layout.fillWidth: true
                                        label: qsTr("Metadata")
                                        value: root.hasMetadata ? root.metadataStandard === 0 ? qsTr("Simple") : qsTr("Expanded") : qsTr("None")
                                    }
                                }
                            }

                            SectionTitle {
                                text: qsTr("Account targets")
                            }

                            Repeater {
                                model: [
                                    { label: qsTr("Definition"), value: definitionTargetField.text, ok: root.validDefinitionTarget },
                                    { label: root.isFungible ? qsTr("Initial holding") : qsTr("Master holding"), value: holdingTargetField.text, ok: root.validHoldingTarget }
                                ]

                                delegate: ColumnLayout {
                                    id: reviewTargetRow

                                    required property var modelData
                                    readonly property bool ready: reviewTargetRow.modelData.value.length > 0 && reviewTargetRow.modelData.ok

                                    Layout.fillWidth: true
                                    spacing: Theme.spacing.tiny

                                    KeyValue {
                                        Layout.fillWidth: true
                                        label: reviewTargetRow.modelData.label
                                        value: reviewTargetRow.ready ? qsTr("Ready") : qsTr("Needs input")
                                        valueColor: reviewTargetRow.ready ? Theme.palette.success : Theme.palette.error
                                    }

                                    LogosText {
                                        Layout.fillWidth: true
                                        elide: Text.ElideMiddle
                                        font.family: Theme.typography.mono
                                        font.pixelSize: Theme.typography.secondaryText
                                        color: reviewTargetRow.modelData.value.length > 0 ? Theme.palette.text : Theme.palette.textTertiary
                                        text: reviewTargetRow.modelData.value.length > 0 ? reviewTargetRow.modelData.value : qsTr("Missing")
                                    }
                                }
                            }

                            LogosNotice {
                                Layout.fillWidth: true
                                message: root.isFungible ? qsTr("Submitted to the Token Program.") : qsTr("Submitted to the NFT Program, with the metadata on the definition.")
                            }

                            LogosNotice {
                                objectName: "tokenCreateResult"

                                Layout.fillWidth: true
                                severity: root.errorMessage.length > 0 ? LogosNotice.Error : root.prepared ? LogosNotice.Success : LogosNotice.Info
                                message: root.errorMessage.length > 0 ? root.errorMessage : root.preparedMessage
                                shown: root.prepared || root.errorMessage.length > 0
                            }

                            LogosButtonRow {
                                Layout.fillWidth: true
                                leftActions: [
                                    LogosButton {
                                        id: backToAccountsButton

                                        objectName: "tokenBackToAccountsButton"

                                        Accessible.name: qsTr("Back to account targets")
                                        enabled: !root.prepared && !root.submitting
                                        text: qsTr("Back")
                                        onClicked: root.step = 1
                                    }
                                ]
                                rightActions: [
                                    LogosButton {
                                        id: prepareButton

                                        objectName: "tokenPrepareButton"

                                        variant: LogosButton.Variant.Primary
                                        Accessible.name: qsTr("Create token definition")
                                        enabled: root.canSubmit
                                        text: root.submitting ? qsTr("Submitting…") : root.prepared ? qsTr("Transaction submitted") : !root.walletReady ? root.synchronizing ? qsTr("Synchronizing wallet…") : qsTr("Connect wallet to create") : root.canPrepare ? qsTr("Create token definition") : qsTr("Complete required fields")
                                        onClicked: root.prepareDefinition()
                                    }
                                ]
                            }

                            LogosButton {
                                id: inspectButton

                                objectName: "tokenInspectButton"

                                Layout.fillWidth: true
                                visible: root.prepared
                                Accessible.name: qsTr("Inspect token definition")
                                text: qsTr("Open in Inspect")
                                onClicked: root.requestInspect(root.submittedDefinitionId, root.submittedDefinitionType)
                            }

                            LogosButton {
                                id: createAnotherButton

                                objectName: "tokenCreateAnotherButton"

                                Layout.fillWidth: true
                                visible: root.prepared
                                Accessible.name: qsTr("Create another token definition")
                                text: qsTr("Create another")
                                onClicked: root.startOver()
                            }
                        }
                    }
                }

                side: LogosFrame {
                    id: summaryPanel

                    padding: Theme.spacing.large
                    radius: Theme.spacing.radiusXlarge
                    backgroundColor: Theme.palette.backgroundTertiary
                    borderColor: Theme.palette.borderSubtle

                    ColumnLayout {
                        id: summaryContent

                        width: parent.width
                        spacing: Theme.spacing.medium

                        LogosText {
                            Layout.fillWidth: true
                            font.pixelSize: Theme.typography.subtitleText
                            font.weight: Theme.typography.weightBold
                            wrapMode: Text.Wrap
                            text: qsTr("Definition summary")
                        }

                        LogosItemLayout {
                            Layout.fillWidth: true

                            leading: KindBadge {
                                fungible: root.isFungible
                                text: root.isFungible ? qsTr("Fungible") : qsTr("Non-fungible")
                            }

                            LogosText {
                                elide: Text.ElideRight
                                font.pixelSize: Theme.typography.subtitleText
                                font.weight: Theme.typography.weightBold
                                text: nameField.text.length > 0 ? nameField.text : qsTr("Untitled definition")
                            }
                        }

                        KeyValue {
                            Layout.fillWidth: true
                            label: root.supplyLabel
                            value: root.supplyValue
                            valueColor: root.validSupply ? Theme.palette.text : Theme.palette.error
                        }

                        KeyValue {
                            Layout.fillWidth: true
                            label: root.isFungible ? qsTr("Authority") : qsTr("Printing")
                            value: root.authorityValue
                            valueElide: Text.ElideMiddle
                        }

                        KeyValue {
                            Layout.fillWidth: true
                            label: qsTr("Metadata")
                            value: root.hasMetadata ? root.metadataStandard === 0 ? qsTr("Simple") : qsTr("Expanded") : qsTr("Not included")
                        }

                        Divider {}

                        LogosNotice {
                            Layout.fillWidth: true
                            severity: root.validTargetCount === root.targetCount ? LogosNotice.Success : LogosNotice.Warning
                            title: root.validTargetCount === root.targetCount ? qsTr("All targets look valid") : qsTr("%1 of %2 targets ready").arg(root.validTargetCount).arg(root.targetCount)
                            message: root.step === 0 ? qsTr("Account targets appear next.") : root.step === 1 ? qsTr("Review unlocks when every target is valid.") : root.prepared ? (root.isFungible ? qsTr("Transaction submitted to the Token Program.") : qsTr("Transaction submitted to the NFT Program.")) : qsTr("Ready for final review.")
                        }

                        LogosButton {
                            id: summaryContinueButton

                            objectName: "tokenSummaryContinueButton"

                            Layout.fillWidth: true
                            visible: root.step === 0 && stage.sideBySide
                            variant: LogosButton.Variant.Primary
                            Accessible.name: qsTr("Continue to account targets")
                            enabled: root.canContinue
                            text: root.canContinue ? qsTr("Continue to account targets") : qsTr("Complete required fields")
                            onClicked: root.step = 1
                        }
                    }
                }
            }
        }
    }
}
