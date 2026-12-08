pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

import Logos.Theme
import Logos.Controls
import Logos.Layouts

import "../components/liquidity"

// The saved URL is editable independently of environment overrides and the
// provenance of the registry snapshot currently used by the app.
LogosDialog {
    id: root

    property var backend: null
    readonly property var registryStatus: Object.assign({
        source: "none", effectiveUrl: "", snapshotUrl: "", override: "",
        loading: false, error: ""
    }, backend ? backend.registryStatus : {})

    AmmTheme { id: theme }

    component DetailLabel: LogosText {
        Layout.fillWidth: true
        color: theme.colors.textSecondary
        font.pixelSize: Theme.typography.secondaryText
        wrapMode: Text.Wrap
    }

    parent: Overlay.overlay
    title: qsTr("Settings")
    preferredWidth: 440
    focus: true
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside

    onOpened: {
        registryUrlField.text = root.backend ? (root.backend.registryUrl || "") : ""
        networkSelector.syncSelection()
    }

    rightActions: [
        LogosButton {
            objectName: "settingsCloseButton"
            text: qsTr("Close")
            onClicked: root.close()
        }
    ]

    body: ColumnLayout {
        spacing: Theme.spacing.medium

        LogosText {
            Layout.fillWidth: true
            text: qsTr("Registry")
            font.weight: Theme.typography.weightBold
        }

        LogosFormField {
            Layout.fillWidth: true
            label: qsTr("Configured registry URL")
            help: qsTr("Saved URL for known tokens and pools. Environment settings can override it. Leave empty to load none when no override is set.")

            LogosTextField {
                id: registryUrlField
                objectName: "settingsRegistryUrlField"
                textInput.Accessible.name: registryUrlField.Accessible.name
                textInput.Accessible.description: registryUrlField.Accessible.description
                text: root.backend ? (root.backend.registryUrl || "") : ""
                placeholderText: qsTr("https://…/amm-registry.json")
            }
        }

        LogosButton {
            objectName: "settingsRegistrySaveButton"
            Layout.fillWidth: true
            variant: LogosButton.Variant.Primary
            text: qsTr("Save")
            onClicked: {
                if (root.backend)
                    root.backend.saveRegistryUrl(registryUrlField.text)
            }
        }

        DetailLabel {
            objectName: "settingsRegistrySource"
            color: theme.colors.textPrimary
            text: {
                switch (root.registryStatus.source) {
                case "local": return qsTr("Active source: Local configuration")
                case "remote": return qsTr("Active source: Remote registry")
                case "cache": return qsTr("Active source: Cached registry")
                default: return qsTr("Active source: None")
                }
            }
        }

        DetailLabel {
            objectName: "settingsRegistrySnapshotUrl"
            visible: root.registryStatus.snapshotUrl.length > 0
            text: root.registryStatus.source === "cache"
                ? qsTr("Cached from: %1").arg(root.registryStatus.snapshotUrl)
                : qsTr("Loaded from: %1").arg(root.registryStatus.snapshotUrl)
        }

        DetailLabel {
            objectName: "settingsRegistryEffectiveUrl"
            visible: root.registryStatus.effectiveUrl.length > 0
            text: qsTr("Requested registry URL: %1").arg(root.registryStatus.effectiveUrl)
        }

        DetailLabel {
            objectName: "settingsRegistryOverride"
            visible: root.registryStatus.override.length > 0
            text: qsTr("Environment override: %1. Change the environment and restart to use the configured URL.")
                .arg(root.registryStatus.override)
        }

        DetailLabel {
            objectName: "settingsRegistryRefreshStatus"
            visible: root.registryStatus.loading || root.registryStatus.error.length > 0
            color: root.registryStatus.error.length > 0 ? theme.colors.warning : theme.colors.textSecondary
            text: {
                const retained = root.registryStatus.source !== "none"
                if (root.registryStatus.loading)
                    return retained ? qsTr("Refreshing registry. Current data remains in use.")
                                    : qsTr("Loading registry…")
                let error = ""
                switch (root.registryStatus.error) {
                case "fetch_failed": error = qsTr("Registry request failed."); break
                case "invalid_registry": error = qsTr("Requested registry is invalid."); break
                case "no_networks": return qsTr("Requested registry has no available networks.")
                default: return ""
                }
                return retained ? qsTr("%1 Current data remains in use.").arg(error)
                                : qsTr("%1 No registry data is loaded.").arg(error)
            }
        }

        LogosFormField {
            Layout.fillWidth: true
            visible: networkSelector.count > 0
            label: qsTr("Network")

            LogosComboBox {
                id: networkSelector
                objectName: "settingsNetworkSelector"
                visible: count > 0
                textRole: "name"
                valueRole: "id"
                model: root.backend ? root.backend.networks : []

                function syncSelection() {
                    if (!root.backend || count === 0)
                        return
                    const i = indexOfValue(root.backend.activeNetwork)
                    currentIndex = i >= 0 ? i : 0
                }
                Component.onCompleted: syncSelection()
                onCountChanged: syncSelection()
                Connections {
                    target: root.backend
                    function onActiveNetworkChanged() { networkSelector.syncSelection() }
                }

                onActivated: {
                    if (root.backend)
                        root.backend.selectNetwork(currentValue)
                }
            }
        }

        DetailLabel {
            objectName: "settingsNetworkUnavailable"
            visible: networkSelector.count === 0
            text: {
                if (root.registryStatus.source === "local")
                    return qsTr("Network selection is unavailable with local configuration.")
                if (root.registryStatus.loading)
                    return qsTr("Networks will appear when a registry loads.")
                if (root.registryStatus.error === "no_networks")
                    return qsTr("Add networks to the registry or choose another registry URL.")
                if (root.registryStatus.error.length > 0)
                    return qsTr("No networks are available because the registry could not be loaded.")
                if (root.registryStatus.source === "none")
                    return qsTr("No registry is configured. Set a URL or an environment override to load networks.")
                return qsTr("This registry has no available networks.")
            }
        }
    }
}
