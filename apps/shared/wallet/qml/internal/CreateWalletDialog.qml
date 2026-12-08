import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

import Logos.Theme
import Logos.Controls
import Logos.Layouts

// Creates a wallet, then shows its recovery phrase until the user says it is
// backed up. Nothing closes it while it works or while the phrase shows.
LogosDialog {
    id: root

    property string walletHome: ""
    property string mnemonic: ""
    // Why creating the wallet failed; the fields' own errors are apart.
    property string errorText: ""
    property string passwordError: ""
    property string confirmError: ""
    property bool busy: false
    property bool syncing: false
    property bool syncProgressKnown: false
    property int syncCurrentBlock: 0
    property int syncTargetBlock: 0
    property int syncRemainingBlocks: 0
    property string syncError: ""

    readonly property bool showingPhrase: root.mnemonic.length > 0

    signal createRequested(string password)
    signal copyRequested(string text)
    signal cancelSyncRequested()

    function tryCreate() {
        root.errorText = ""
        root.passwordError = passwordField.text.length === 0 ? qsTr("Password cannot be empty.") : ""
        root.confirmError = root.passwordError.length === 0 && passwordField.text !== confirmField.text
            ? qsTr("Passwords do not match.") : ""
        if (root.passwordError.length > 0 || root.confirmError.length > 0)
            return
        root.createRequested(passwordField.text)
    }

    parent: Overlay.overlay
    title: root.showingPhrase ? qsTr("Back up recovery phrase") : qsTr("Create wallet")
    preferredWidth: 420
    fullPage: true
    closePolicy: root.busy || root.showingPhrase
        ? Popup.NoAutoClose
        : Popup.CloseOnEscape | Popup.CloseOnPressOutside

    onAboutToShow: {
        passwordField.text = ""
        confirmField.text = ""
        acknowledgement.checked = false
        root.errorText = ""
        root.passwordError = ""
        root.confirmError = ""
        root.mnemonic = ""
    }
    onOpened: passwordField.forceActiveFocus()

    body: ColumnLayout {
        spacing: Theme.spacing.large

        ColumnLayout {
            Layout.fillWidth: true
            spacing: Theme.spacing.large
            visible: !root.showingPhrase

            LogosText {
                Layout.fillWidth: true
                text: root.walletHome.length > 0
                    ? qsTr("Wallet will be stored at %1").arg(root.walletHome)
                    : qsTr("Wallet will use default storage")
                color: Theme.palette.textSecondary
                wrapMode: Text.WrapAtWordBoundaryOrAnywhere
            }

            LogosFormField {
                Layout.fillWidth: true
                label: qsTr("Password")
                error: root.passwordError

                LogosTextField {
                    id: passwordField
                    objectName: "walletPasswordField"
                    textInput.Accessible.name: passwordField.Accessible.name
                    textInput.Accessible.description: passwordField.Accessible.description
                    placeholderText: qsTr("Password")
                    echoMode: TextInput.Password
                    enabled: !root.busy
                    Keys.onReturnPressed: root.tryCreate()
                }
            }

            LogosFormField {
                Layout.fillWidth: true
                label: qsTr("Confirm password")
                error: root.confirmError

                LogosTextField {
                    id: confirmField
                    objectName: "walletConfirmPasswordField"
                    textInput.Accessible.name: confirmField.Accessible.name
                    textInput.Accessible.description: confirmField.Accessible.description
                    placeholderText: qsTr("Confirm password")
                    echoMode: TextInput.Password
                    enabled: !root.busy
                    Keys.onReturnPressed: root.tryCreate()
                }
            }

            LogosNotice {
                objectName: "walletCreateError"
                Layout.fillWidth: true
                shown: root.errorText.length > 0
                severity: LogosNotice.Error
                message: root.errorText
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: Theme.spacing.large
            visible: root.showingPhrase

            LogosText {
                Layout.fillWidth: true
                text: qsTr("Write these words down in order. Anyone with this phrase can control this wallet.")
                color: Theme.palette.textSubtle
                wrapMode: Text.WordWrap
            }

            LogosFrame {
                Layout.fillWidth: true
                backgroundColor: Theme.palette.backgroundTertiary
                borderColor: Theme.palette.borderSubtle

                LogosText {
                    id: phraseLabel
                    objectName: "walletMnemonic"
                    width: parent.width
                    text: root.mnemonic
                    font.weight: Theme.typography.weightBold
                    wrapMode: Text.WordWrap
                }
            }

            LogosNotice {
                objectName: "walletSyncStatus"
                Layout.fillWidth: true
                shown: root.syncing || root.syncError.length > 0
                severity: root.syncError.length > 0 ? LogosNotice.Error : LogosNotice.Info
                // The status as text, for the tests.
                readonly property string text: message
                message: root.syncError.length > 0
                    ? qsTr("Synchronization failed: %1").arg(root.syncError)
                    : root.syncProgressKnown && root.syncTargetBlock > 0
                        ? qsTr("Synchronizing wallet: %1 / %2 (%3 blocks left)")
                            .arg(root.syncCurrentBlock)
                            .arg(root.syncTargetBlock)
                            .arg(root.syncRemainingBlocks)
                        : qsTr("Synchronizing wallet…")
            }

            LogosButton {
                objectName: "walletCancelSyncButton"
                Layout.fillWidth: true
                visible: root.syncing
                text: qsTr("Cancel synchronization")
                onClicked: root.cancelSyncRequested()
            }

            LogosButton {
                Layout.fillWidth: true
                text: qsTr("Copy recovery phrase")
                onClicked: root.copyRequested(root.mnemonic)
            }

            LogosCheckbox {
                id: acknowledgement
                objectName: "walletBackupAcknowledgement"
                Layout.fillWidth: true
                text: qsTr("I have safely backed up my recovery phrase")
            }
        }
    }

    leftActions: [
        LogosButton {
            visible: !root.showingPhrase
            text: qsTr("Cancel")
            enabled: !root.busy
            onClicked: root.close()
        }
    ]

    rightActions: [
        LogosButton {
            id: createButton
            objectName: "createWalletButton"
            visible: !root.showingPhrase
            variant: LogosButton.Variant.Primary
            text: root.busy ? qsTr("Creating...") : qsTr("Create wallet")
            enabled: !root.busy
            onClicked: root.tryCreate()
        },
        LogosButton {
            objectName: "walletContinueButton"
            visible: root.showingPhrase
            variant: LogosButton.Variant.Primary
            text: qsTr("Continue")
            enabled: acknowledgement.checked
            onClicked: root.close()
        }
    ]
}
