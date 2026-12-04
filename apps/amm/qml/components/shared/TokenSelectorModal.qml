pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

import Logos.Theme
import Logos.Controls
import Logos.Layouts

import "TokenVisuals.js" as TokenVisuals

// Picks a token: a search, the popular ones and the list. Centred beside a wide
// page, the whole page on a phone.
LogosDialog {
    id: root

    required property var theme
    property var tokens: []
    property string searchText: ""
    property string searchPlaceholder: qsTr("Search tokens")
    property string popularTitle: qsTr("Popular tokens")
    property string listTitle: qsTr("Tokens by 24H volume")
    property bool allowCustomEntry: false
    property var disabledReasonForCode: function(code) {
        return qsTr("This token is unavailable (%1).").arg(code || "unknown")
    }
    property var detailForToken: function(token) {
        return token && token.balance !== undefined
                ? qsTr("Balance %1").arg(token.balance) : ""
    }
    readonly property var rows: root.filteredTokens()
    readonly property var popularTokens: root.selectableTokens().slice(0, 5)
    readonly property bool compact: root.height < 360
    readonly property bool showPopular: root.popularTokens.length > 0 && root.height >= 440

    signal tokenSelected(var token)
    signal tokenEntered(string value)

    parent: Overlay.overlay
    title: qsTr("Select a token")
    preferredWidth: 480
    // As tall as the window allows, up to this: the list scrolls inside.
    implicitHeight: 600
    fullPage: true
    focus: true
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside

    onOpened: {
        root.searchText = ""
        searchField.text = ""
        Qt.callLater(function() { searchField.textInput.forceActiveFocus() })
    }

    rightActions: [
        LogosButton {
            text: qsTr("Cancel")
            onClicked: root.close()
        }
    ]

    contentItem: ColumnLayout {
        spacing: root.compact ? Theme.spacing.small : Theme.spacing.large

        LogosSearchBar {
            id: searchField

            objectName: "tokenSearchField"

            Layout.fillWidth: true
            placeholderText: root.searchPlaceholder
            onTextChanged: root.searchText = text
            onSubmitted: function(text) { root.acceptInput(text) }
        }

        LogosText {
            Layout.fillWidth: true
            visible: root.showPopular
            text: root.popularTitle
            color: root.theme.colors.textSecondary
        }

        Flow {
            Layout.fillWidth: true
            visible: root.showPopular
            spacing: Theme.spacing.small

            Repeater {
                model: root.popularTokens

                delegate: AmmTokenSelectButton {
                    required property var modelData

                    theme: root.theme
                    hasToken: true
                    tokenColor: root.tokenColor(modelData)
                    tokenLetter: root.tokenLetter(modelData)
                    showIndicator: false
                    text: root.tokenSymbol(modelData).length > 0
                          ? root.tokenSymbol(modelData) : root.tokenName(modelData)
                    maximumTextWidth: 84
                    onClicked: root.chooseToken(modelData)
                }
            }
        }

        LogosText {
            Layout.fillWidth: true
            visible: !root.compact
            text: root.listTitle
            color: root.theme.colors.textSecondary
        }

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            ListView {
                id: tokenList

                objectName: "tokenList"

                anchors.fill: parent
                clip: true
                spacing: Theme.spacing.tiny
                model: root.rows
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: LogosScrollBar { }

                delegate: Item {
                    id: tokenRow
                    objectName: "tokenListItem"

                    required property var modelData
                    // Exposed for UI tests to read the row's token (see swap.mjs).
                    readonly property string tokenSymbol: root.tokenSymbol(modelData)
                                                          || root.tokenName(modelData)
                    readonly property bool selectable: root.isSelectable(modelData)
                    readonly property string disabledReason: root.disabledReasonForCode(
                                                                 modelData.code
                                                                 || modelData.status)
                    readonly property bool pointerHovered: rowHover.containsMouse
                    // The reason is on the row; the tooltip only repeats it.
                    readonly property bool disabledReasonVisible: (pointerHovered || activeFocus)
                                                                   && !selectable

                    width: ListView.view.width
                    implicitHeight: Math.max(Theme.size.touchTarget,
                                             rowLayout.implicitHeight + 2 * Theme.spacing.small)
                    height: implicitHeight
                    activeFocusOnTab: true
                    Accessible.role: Accessible.Button
                    Accessible.name: root.tokenName(modelData)
                    Accessible.description: selectable
                                            ? root.detailForToken(modelData)
                                            : disabledReason
                    Accessible.onPressAction: tokenRow.activate()
                    Keys.onReturnPressed: function(event) {
                        tokenRow.activate()
                        event.accepted = true
                    }
                    Keys.onEnterPressed: function(event) {
                        tokenRow.activate()
                        event.accepted = true
                    }
                    Keys.onSpacePressed: function(event) {
                        tokenRow.activate()
                        event.accepted = true
                    }

                    Rectangle {
                        anchors.fill: parent
                        radius: Theme.spacing.radiusLarge
                        color: tokenRow.pointerHovered || tokenRow.activeFocus
                               ? root.theme.colors.panelBg : "transparent"
                    }

                    LogosItemLayout {
                        id: rowLayout

                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.leftMargin: Theme.spacing.small
                        anchors.rightMargin: Theme.spacing.small

                        leading: TokenAvatar {
                            theme: root.theme
                            symbol: tokenRow.tokenSymbol
                            size: Theme.size.controlMedium
                        }

                        ColumnLayout {
                            spacing: Theme.spacing.tiny

                            LogosText {
                                Layout.fillWidth: true
                                text: root.tokenName(tokenRow.modelData)
                                color: tokenRow.selectable
                                       ? root.theme.colors.textPrimary
                                       : root.theme.colors.textPlaceholder
                                elide: Text.ElideRight
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Theme.spacing.small

                                LogosText {
                                    visible: text.length > 0
                                    text: root.tokenSymbol(tokenRow.modelData)
                                    color: root.theme.colors.textSecondary
                                    font.pixelSize: Theme.typography.secondaryText
                                }

                                LogosText {
                                    Layout.fillWidth: true
                                    text: root.shortAddress(root.tokenAddress(tokenRow.modelData))
                                    color: root.theme.colors.textPlaceholder
                                    font.family: Theme.typography.mono
                                    font.pixelSize: Theme.typography.secondaryText
                                    elide: Text.ElideMiddle
                                }
                            }

                            LogosText {
                                Layout.fillWidth: true
                                visible: !tokenRow.selectable
                                text: tokenRow.disabledReason
                                color: root.theme.colors.textSecondary
                                font.pixelSize: Theme.typography.secondaryText
                                wrapMode: Text.Wrap
                            }
                        }

                        meta: LogosText {
                            visible: text.length > 0
                            text: root.detailForToken(tokenRow.modelData)
                            color: root.theme.colors.textSecondary
                            font.pixelSize: Theme.typography.secondaryText
                            horizontalAlignment: Text.AlignRight
                        }
                    }

                    MouseArea {
                        id: rowHover

                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: tokenRow.selectable
                                     ? Qt.PointingHandCursor : Qt.ForbiddenCursor
                        onClicked: tokenRow.activate()
                    }

                    ToolTip.visible: tokenRow.disabledReasonVisible
                    ToolTip.text: tokenRow.disabledReason

                    function activate() {
                        if (tokenRow.selectable)
                            root.chooseToken(tokenRow.modelData)
                    }
                }
            }

            Button {
                id: customEntryButton

                anchors.top: parent.top
                anchors.left: parent.left
                anchors.right: parent.right
                visible: root.rows.length === 0
                         && root.allowCustomEntry
                         && root.searchText.trim().length > 0
                topPadding: Theme.spacing.small
                bottomPadding: Theme.spacing.small
                text: qsTr("Use TokenDefinition address")
                onClicked: root.acceptInput(root.searchText)

                contentItem: ColumnLayout {
                    spacing: Theme.spacing.tiny

                    LogosText {
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.spacing.small
                        text: qsTr("Use TokenDefinition address")
                        color: root.theme.colors.textPrimary
                        font.weight: Theme.typography.weightMedium
                        elide: Text.ElideRight
                    }

                    LogosText {
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.spacing.small
                        text: root.searchText
                        color: root.theme.colors.textSecondary
                        font.family: Theme.typography.mono
                        font.pixelSize: Theme.typography.secondaryText
                        elide: Text.ElideMiddle
                    }
                }

                background: Rectangle {
                    radius: Theme.spacing.radiusLarge
                    color: customEntryButton.hovered || customEntryButton.activeFocus
                           ? root.theme.colors.panelBg : "transparent"
                }
            }

            LogosText {
                anchors.top: parent.top
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.topMargin: Theme.spacing.large
                visible: root.rows.length === 0
                         && (!root.allowCustomEntry
                             || root.searchText.trim().length === 0)
                text: qsTr("No tokens found")
                color: root.theme.colors.textSecondary
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
            }
        }
    }

    function filteredTokens() {
        var needle = root.searchText.trim().toLowerCase()
        if (needle.length === 0)
            return root.tokens
        var result = []
        for (var i = 0; i < root.tokens.length; ++i) {
            var token = root.tokens[i]
            if (root.tokenName(token).toLowerCase().indexOf(needle) >= 0
                    || root.tokenSymbol(token).toLowerCase().indexOf(needle) >= 0
                    || root.tokenAddress(token).toLowerCase().indexOf(needle) >= 0)
                result.push(token)
        }
        return result
    }

    function selectableTokens() {
        var result = []
        for (var i = 0; i < root.tokens.length; ++i) {
            if (root.isSelectable(root.tokens[i]))
                result.push(root.tokens[i])
        }
        return result
    }

    function acceptInput(value) {
        var entered = String(value || "").trim()
        if (entered.length === 0)
            return
        var lowered = entered.toLowerCase()
        for (var i = 0; i < root.tokens.length; ++i) {
            var token = root.tokens[i]
            if (root.tokenAddress(token).toLowerCase() === lowered
                    || root.tokenName(token).toLowerCase() === lowered
                    || root.tokenSymbol(token).toLowerCase() === lowered) {
                if (root.isSelectable(token))
                    root.chooseToken(token)
                else {
                    root.tokenEntered(root.tokenAddress(token))
                    root.close()
                }
                return
            }
        }
        if (root.rows.length === 1 && root.isSelectable(root.rows[0])) {
            root.chooseToken(root.rows[0])
            return
        }
        if (root.allowCustomEntry) {
            root.tokenEntered(entered)
            root.close()
        }
    }

    function chooseToken(token) {
        if (!root.isSelectable(token))
            return
        root.tokenSelected(token)
        root.close()
    }

    function isSelectable(token) {
        return token && token.selectable !== false
    }

    function tokenName(token) {
        if (!token)
            return qsTr("Unknown token")
        return String(token.name || token.symbol || qsTr("Unknown token"))
    }

    function tokenSymbol(token) {
        return token ? String(token.symbol || "") : ""
    }

    function tokenAddress(token) {
        return token ? String(token.definitionId || token.address || "") : ""
    }

    function tokenColor(token) {
        // Token config carries no color field; derive it from the symbol the
        // same way TokenInput / PoolsPage do (AmmTheme.tokenColor). Fall back to
        // the name for resolved tokens (e.g. custom ids) that carry no symbol.
        return token ? root.theme.tokenColor(root.tokenSymbol(token) || root.tokenName(token))
                     : root.theme.colors.noTokenCircle
    }

    function tokenLetter(token) {
        return token ? TokenVisuals.letterFor(root.tokenSymbol(token) || root.tokenName(token)) : ""
    }

    function shortAddress(value) {
        var text = String(value || "")
        return text.length > 14 ? text.slice(0, 7) + "..." + text.slice(-5) : text
    }
}
