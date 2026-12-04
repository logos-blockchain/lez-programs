import QtQuick
import QtTest
import Logos.Wallet as Wallet
import WalletContractTest

Item {
    id: root
    width: 800
    height: 600

    Component {
        id: backendComponent
        WalletReplica { }
    }

    Component {
        id: controlComponent
        Wallet.WalletControl {
            width: 320
            viewportWidth: 800
        }
    }

    TestCase {
        name: "WalletContract"
        when: windowShown

        function connectWallet() {
            const backend = createTemporaryObject(backendComponent, root)
            verify(backend)
            const control = createTemporaryObject(controlComponent, root, { wallet: backend })
            verify(control)
            mouseClick(findChild(control, "walletConnectButton"))
            tryCompare(control, "synchronizing", true)
            return { backend, control }
        }

        function createControl(walletPassword = "test-password", key = 0) {
            const fixture = connectWallet()
            const backend = fixture.backend
            const control = fixture.control
            backend.completeOpen("closed", "wrong_password")
            const dialog = findChild(control, "unlockWalletDialog")
            tryCompare(dialog, "opened", true)
            const password = findChild(control, "unlockWalletPasswordField")
            password.text = walletPassword
            if (key) {
                tryCompare(password.textInput, "activeFocus", true)
                keyClick(key, key === Qt.Key_Enter ? Qt.KeypadModifier : Qt.NoModifier)
            } else {
                mouseClick(findChild(control, "unlockWalletButton"))
            }
            compare(backend.lastPassword, walletPassword)
            compare(password.text, "")
            tryCompare(control, "synchronizing", true)
            return { backend, control }
        }

        function test_acceptedOpenRemainsBusyUntilCompletion_data() {
            return [{ tag: "button", password: "test-password", key: 0 },
                    { tag: "empty-password attempt", password: "", key: 0 },
                    { tag: "return", password: "test-password", key: Qt.Key_Return },
                    { tag: "keypad enter", password: "test-password", key: Qt.Key_Enter }]
        }

        function test_acceptedOpenRemainsBusyUntilCompletion(data) {
            const fixture = createControl(data.password, data.key)
            compare(fixture.control.busy, true)
            compare(fixture.control.waitingForWallet, true)
            compare(findChild(fixture.control, "walletConnectButton").enabled, false)

            fixture.backend.completeOpen("ready")
            tryCompare(fixture.control, "connected", true)
            compare(fixture.control.busy, false)
            compare(fixture.control.waitingForWallet, false)
        }

        function test_sharedWalletConnectsWithoutPasswordPrompt() {
            const fixture = connectWallet()
            fixture.backend.completeOpen("ready")
            tryCompare(fixture.control, "connected", true)
            compare(findChild(fixture.control, "unlockWalletDialog").opened, false)
        }

        function test_asyncOpenFailureShowsProviderError() {
            const fixture = createControl()
            fixture.backend.completeOpen("error", "Capability authorization failed")

            const dialog = findChild(fixture.control, "walletMessageDialog")
            tryCompare(dialog, "opened", true)
            verify(dialog.message.indexOf("Capability authorization failed") >= 0)
            compare(fixture.control.connected, false)
            compare(fixture.control.busy, false)
            compare(fixture.control.waitingForWallet, false)
            compare(findChild(fixture.control, "walletConnectButton").enabled, true)
        }

        function test_wrongPasswordAllowsAnotherUnlock() {
            const fixture = createControl("incorrect")
            fixture.backend.completeOpen("closed", "wrong_password")

            const message = findChild(fixture.control, "walletMessageDialog")
            tryCompare(message, "opened", true)
            compare(message.message, "Incorrect wallet password. Try again.")
            compare(findChild(fixture.control, "walletSyncErrorButton").visible, false)
            message.close()
            // Connect retries without a password and asks only once the wallet is still locked.
            mouseClick(findChild(fixture.control, "walletConnectButton"))
            tryCompare(fixture.control, "synchronizing", true)
            compare(findChild(fixture.control, "unlockWalletDialog").opened, false)
            fixture.backend.completeOpen("closed", "wrong_password")
            tryCompare(findChild(fixture.control, "unlockWalletDialog"), "opened", true)
        }

        // After a wrong password, another app may open the shared wallet: Connect adopts it.
        function test_connectAdoptsAWalletOpenedSinceAWrongPassword() {
            const fixture = createControl("incorrect")
            fixture.backend.completeOpen("closed", "wrong_password")
            const message = findChild(fixture.control, "walletMessageDialog")
            tryCompare(message, "opened", true)
            message.close()

            mouseClick(findChild(fixture.control, "walletConnectButton"))
            compare(fixture.backend.lastPassword, "incorrect")  // no new password asked for
            fixture.backend.completeOpen("ready")
            tryCompare(fixture.control, "connected", true)
            compare(findChild(fixture.control, "unlockWalletDialog").opened, false)
        }

        // The dialog closes on unlock, so a slow sync shows its progress and can be cancelled.
        function test_syncAfterUnlockShowsProgressAndCancels() {
            const fixture = createControl()
            compare(findChild(fixture.control, "unlockWalletDialog").opened, false)
            fixture.backend.reportSync(10, 40)
            tryCompare(fixture.control, "syncProgressKnown", true)
            const cancel = findChild(fixture.control, "walletCancelSyncButton")
            tryCompare(cancel, "visible", true)
            mouseClick(cancel)
            compare(fixture.backend.cancelCalls, 1)
            fixture.backend.completeOpen("error", "sync_cancelled")
            const message = findChild(fixture.control, "walletMessageDialog")
            tryCompare(message, "opened", true)
            verify(message.message.indexOf("sync_cancelled") >= 0)
            compare(fixture.control.busy, false)
            compare(fixture.control.connected, false)
            compare(findChild(fixture.control, "unlockWalletDialog").opened, false)
        }

        // A prompt left open closes once the wallet opens without it.
        function test_openPromptClosesWhenTheWalletOpensElsewhere() {
            const fixture = connectWallet()
            fixture.backend.completeOpen("closed", "wrong_password")
            const dialog = findChild(fixture.control, "unlockWalletDialog")
            tryCompare(dialog, "opened", true)
            fixture.backend.completeOpen("ready")
            tryCompare(dialog, "opened", false)
            tryCompare(fixture.control, "connected", true)
        }
    }
}
