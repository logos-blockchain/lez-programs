import QtQuick 2.15
import QtQuick.Layouts 1.15

import Logos.Theme
import Logos.Controls
import Logos.Wallet

import "../shared"
import "../shared/TokenVisuals.js" as TokenVisuals

Rectangle {
    id: root

    property var theme
    property string label: ""
    property string amount: ""
    property string usdValue: ""
    property var token: null
    // The wallet's token holdings (backend.tokenHoldings()); the selector narrows
    // them to this slot's token. The chosen holding id is exposed as selectedHoldingId.
    property var holdings: []
    // The token's definitionId from the current registry snapshot (passed through
    // as-is — base58 or hex). tokenHoldings emits both encodings per holding, so
    // match on whichever this id is: a 64-char hex string filters the holding's
    // definitionIdHex, otherwise the base58 definitionId. (Filtering on a single
    // fixed encoding shows "No funds" whenever the registry uses the other one.)
    readonly property string tokenDefinitionId: root.token ? String(root.token.definitionId || "") : ""
    readonly property bool tokenIdIsHex: /^[0-9a-fA-F]{64}$/.test(root.tokenDefinitionId)
    readonly property string selectedHoldingId: accountSelector.selectedAccountId
    property bool active: true
    // When true, restrict input to digits only — used for the sell-amount
    // field, whose value is sent to the backend as a raw base-units integer
    // string (see decimalToU128Le in AmmUiBackend.cpp); fractional/decimal
    // input there fails opaquely rather than being scaled.
    property bool digitsOnly: false
    // objectName forwarded to the inner TextInput so UI tests can target the
    // sell/buy amount fields deterministically (see apps/amm/tests/).
    property alias inputObjectName: tiInput.objectName
    // objectName forwarded to the token-select button, so tests can open the
    // right picker by objectId rather than fuzzy text.
    property alias buttonObjectName: tokenButton.objectName
    // objectName forwarded to the account selector, so tests can pick the funding
    // holding for this side deterministically.
    property alias selectorObjectName: accountSelector.objectName

    signal tokenClicked()
    signal inputEdited(string newValue)

    Binding {
        target: tiInput
        property: "text"
        value: root.amount
    }

    radius: Theme.spacing.radiusXlarge
    color: root.active ? theme.colors.inputBg : theme.colors.panelBg
    // Height grows with the content: the amount/token row plus the full-width
    // account selector below it.
    implicitHeight: tiContent.implicitHeight + 2 * tiContent.anchors.topMargin

    ColumnLayout {
        id: tiContent
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.leftMargin: Theme.spacing.large
        anchors.rightMargin: Theme.spacing.large
        anchors.topMargin: Theme.spacing.medium
        spacing: Theme.spacing.small

        RowLayout {
            Layout.fillWidth: true
            spacing: Theme.spacing.small

            ColumnLayout {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                spacing: Theme.spacing.tiny

                LogosText {
                    text: root.label
                    color: theme.colors.textSecondary
                }

                Item {
                    Layout.fillWidth: true
                    Layout.preferredHeight: tiInput.implicitHeight

                    TextInput {
                        id: tiInput
                        anchors.fill: parent
                        color: root.active ? theme.colors.textPrimary : theme.colors.textSecondary
                        font.family: Theme.typography.publicSans
                        font.pixelSize: Theme.typography.displayText
                        font.weight: Theme.typography.weightBold
                        selectionColor: theme.colors.selection
                        verticalAlignment: TextInput.AlignVCenter
                        clip: true
                        onTextEdited: {
                            if (root.digitsOnly) {
                                // Amounts are base units (integers) — strip any
                                // character that slips past the validator (e.g.
                                // via paste) before it reaches the backend.
                                var filtered = text.replace(/[^0-9]/g, "")
                                if (filtered !== text)
                                    text = filtered // does not re-trigger onTextEdited
                                root.inputEdited(filtered)
                            } else {
                                root.inputEdited(text)
                            }
                        }
                        validator: RegularExpressionValidator {
                            regularExpression: root.digitsOnly ? /^[0-9]*$/ : /^[0-9]*\.?[0-9]*$/
                        }
                    }

                    LogosText {
                        anchors.fill: parent
                        text: "0"
                        color: theme.colors.textPlaceholder
                        font: tiInput.font
                        visible: tiInput.text === "" && !tiInput.activeFocus
                        verticalAlignment: Text.AlignVCenter
                    }
                }

                LogosText {
                    text: root.usdValue
                    color: theme.colors.textSecondary
                    visible: root.usdValue !== ""
                }
            }

            AmmTokenSelectButton {
                id: tokenButton
                Layout.alignment: Qt.AlignVCenter
                theme: root.theme
                hasToken: root.token !== null
                tokenColor: root.token ? root.theme.tokenColor(root.token.symbol) : root.theme.colors.noTokenCircle
                tokenLetter: root.token ? TokenVisuals.letterFor(root.token.symbol) : ""
                text: root.token ? root.token.symbol : qsTr("Select token")
                Accessible.name: root.token ? qsTr("%1: %2, change token").arg(root.label).arg(root.token.symbol)
                                            : qsTr("%1: select token").arg(root.label)
                onClicked: root.tokenClicked()
            }
        }

        // Which of the user's holdings for this token to use, full width below the
        // amount/token row. Always shown when there is at least one holding
        // (auto-selecting the single one); "No funds" when there are none.
        ProgramAccountSelector {
            id: accountSelector
            // Half width, pinned to the right edge under the token button.
            Layout.alignment: Qt.AlignRight
            Layout.preferredWidth: Math.round(tiContent.width / 2)
            Layout.bottomMargin: Theme.spacing.tiny
            sourceModel: root.holdings
            accountType: "TokenHolding"
            // Match the holding encoding to the configured id's encoding (see
            // tokenDefinitionId above): hex → definitionIdHex, base58 → definitionId.
            stateField: root.tokenIdIsHex ? "definitionIdHex" : "definitionId"
            stateValue: root.tokenIdIsHex ? root.tokenDefinitionId.toLowerCase() : root.tokenDefinitionId
            selectionMode: ProgramAccountSelector.Input
            showWhenSingle: true
            textAlignment: Text.AlignRight
            backgroundColor: root.theme.colors.panelBg
            hoverColor: root.theme.colors.panelHoverBg
            textColor: root.theme.colors.textPrimary
            secondaryTextColor: root.theme.colors.textSecondary
            borderColor: root.theme.colors.borderStrong
            focusColor: root.theme.colors.ctaBg
        }
    }
}
