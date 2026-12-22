import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

import Logos.Theme
import Logos.Controls

// Shows what a transaction will do and asks to confirm it. Centred beside a
// wide page, a sheet across the bottom on a phone. Nothing closes it while it
// is busy; Cancel has the focus, never the confirm.
LogosDialog {
    id: root

    property string cancelText: qsTr("Cancel")
    property string confirmText: qsTr("Confirm")
    property bool busy: false
    property string busyText: qsTr("Submitting…")
    property bool activityBusy: false
    property string activityText: qsTr("Updating…")
    property bool showInlineBusyIndicator: true
    property bool confirmEnabled: true
    property bool closeWhenSettled: true
    readonly property bool actionPending: root.busy || root.activityBusy
    property var snapshot: ({})
    property Component summary: null
    property bool confirmationPending: false

    signal canceled
    signal confirmed(var snapshot)
    signal summaryEdited(var snapshot)

    title: qsTr("Confirm transaction")
    preferredWidth: 420
    closePolicy: root.busy ? Popup.NoAutoClose : Popup.CloseOnEscape | Popup.CloseOnPressOutside
    focus: true

    function cloneSnapshot(value) {
        if (value === undefined || value === null)
            return ({})
        try {
            return JSON.parse(JSON.stringify(value))
        } catch (_error) {
            return value
        }
    }

    function openWithSnapshot(nextSnapshot) {
        root.snapshot = root.cloneSnapshot(nextSnapshot)
        root.confirmationPending = false
        root.open()
    }

    function updateSnapshot(nextSnapshot) {
        root.snapshot = root.cloneSnapshot(nextSnapshot)
    }

    Connections {
        target: summaryLoader.item
        ignoreUnknownSignals: true

        function onSnapshotEdited(snapshot) {
            root.updateSnapshot(snapshot)
            root.summaryEdited(root.snapshot)
        }
    }

    function cancel() {
        if (root.busy)
            return
        root.confirmationPending = false
        root.close()
        root.canceled()
    }

    function confirm() {
        if (root.actionPending || !root.confirmEnabled)
            return
        root.confirmationPending = true
        root.confirmed(root.snapshot)
        if (!root.busy) {
            root.confirmationPending = false
            if (root.closeWhenSettled)
                root.close()
        }
    }

    onOpened: cancelButton.forceActiveFocus()

    // Escape, a press outside and the phone's drag go the way Cancel does.
    onRejected: {
        root.confirmationPending = false
        root.canceled()
    }

    onBusyChanged: {
        if (!root.busy && root.confirmationPending) {
            root.confirmationPending = false
            if (root.closeWhenSettled)
                root.close()
        }
    }

    onSnapshotChanged: {
        if (summaryLoader.item && summaryLoader.item.hasOwnProperty("snapshot"))
            summaryLoader.item.snapshot = root.snapshot
    }

    body: ColumnLayout {
        spacing: Theme.spacing.large

        Loader {
            id: summaryLoader
            objectName: "transactionSummaryLoader"
            Layout.fillWidth: true
            sourceComponent: root.summary
            onLoaded: {
                if (item && item.hasOwnProperty("snapshot"))
                    item.snapshot = root.snapshot
            }
        }

        LogosSpinner {
            Layout.alignment: Qt.AlignHCenter
            visible: root.showInlineBusyIndicator && root.actionPending
            running: visible
            Accessible.name: root.busy ? root.busyText : root.activityText
        }
    }

    leftActions: [
        LogosButton {
            id: cancelButton
            objectName: "transactionCancelButton"
            text: root.cancelText
            enabled: !root.busy
            Accessible.name: text
            onClicked: root.cancel()
        }
    ]

    rightActions: [
        LogosButton {
            id: confirmButton
            objectName: "transactionConfirmButton"
            variant: LogosButton.Variant.Primary
            text: root.busy ? root.busyText : root.confirmText
            enabled: !root.actionPending && root.confirmEnabled
            Accessible.name: text
            onClicked: root.confirm()
        }
    ]
}
