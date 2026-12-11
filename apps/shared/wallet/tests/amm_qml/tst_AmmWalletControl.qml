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
        AmmWalletReplica { }
    }

    Component {
        id: controlComponent
        Wallet.WalletControl {
            width: 320
            viewportWidth: 800
        }
    }

    TestCase {
        name: "AmmWalletControl"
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
                tryCompare(password, "activeFocus", true)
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
            mouseClick(findChild(fixture.control, "walletConnectButton"))
            tryCompare(findChild(fixture.control, "unlockWalletDialog"), "opened", true)
        }
    }
}
