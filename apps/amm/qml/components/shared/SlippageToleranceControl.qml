pragma ComponentBehavior: Bound

import QtQuick 2.15
import QtQuick.Layouts 1.15

import Logos.Theme
import Logos.Controls
import Logos.Layouts

Item {
    id: root

    property real tolerancePercent: 0.5
    property string customText: ""
    readonly property string thresholdText: root.tolerancePercent <= 1 ? qsTr("Standard slippage") : root.tolerancePercent <= 5 ? qsTr("Higher slippage") : qsTr("High slippage risk")
    readonly property string thresholdIcon: root.tolerancePercent <= 1 ? "i" : root.tolerancePercent <= 5 ? "!" : "!!"

    signal toleranceChangeRequested(real tolerancePercent)

    implicitHeight: content.implicitHeight

    Component.onCompleted: root.restoreCustomText()

    onTolerancePercentChanged: {
        if (!customField.textInput.activeFocus) {
            root.restoreCustomText();
        }
    }

    function formatTolerance(value) {
        const amount = Number(value) || 0;
        return amount.toFixed(2).replace(/0+$/, "").replace(/[.]$/, "");
    }

    function restoreCustomText() {
        root.customText = root.formatTolerance(root.tolerancePercent);
    }

    function clampTolerance(value) {
        return Math.max(0.01, Math.min(50, Number(value) || 0));
    }

    function commitPreset(value) {
        const nextValue = root.clampTolerance(value);
        root.customText = root.formatTolerance(nextValue);
        root.toleranceChangeRequested(nextValue);
    }

    function commitCustom() {
        const parsed = Number(root.customText);

        if (root.customText.length === 0 || !isFinite(parsed) || parsed < 0) {
            root.restoreCustomText();
            return;
        }

        root.commitPreset(parsed);
    }

    ColumnLayout {
        id: content

        anchors.fill: parent
        spacing: Theme.spacing.small

        LogosItemLayout {
            spacing: Theme.spacing.small

            Layout.fillWidth: true

            LogosText {
                color: Theme.palette.textSecondary
                font.pixelSize: Theme.typography.secondaryText
                text: qsTr("Slippage tolerance")
                wrapMode: Text.Wrap
            }

            meta: LogosText {
                color: root.tolerancePercent <= 1 ? Theme.palette.success
                     : root.tolerancePercent <= 5 ? Theme.palette.warning : Theme.palette.error
                font.weight: Theme.typography.weightBold
                font.pixelSize: Theme.typography.secondaryText
                horizontalAlignment: Text.AlignRight
                text: root.thresholdText
                wrapMode: Text.Wrap

                Layout.preferredWidth: implicitWidth
                Layout.fillWidth: true
            }
        }

        // The presets and the custom value, wrapping where the card is narrow.
        Flow {
            spacing: Theme.spacing.small

            Layout.fillWidth: true

            Repeater {
                model: [
                    { value: 0.1, text: qsTr("0.1%"), name: qsTr("Set slippage tolerance to 0.1 percent") },
                    { value: 0.5, text: qsTr("0.5%"), name: qsTr("Set slippage tolerance to 0.5 percent") },
                    { value: 1.0, text: qsTr("1.0%"), name: qsTr("Set slippage tolerance to 1.0 percent") }
                ]

                delegate: LogosButton {
                    required property var modelData
                    readonly property bool selected: Math.abs(root.tolerancePercent - modelData.value) < 0.000001

                    compact: true
                    variant: selected ? LogosButton.Variant.Primary : LogosButton.Variant.Secondary
                    text: modelData.text
                    Accessible.name: modelData.name
                    onClicked: root.commitPreset(modelData.value)
                }
            }

            LogosTextField {
                id: customField

                objectName: "slippageCustomField"
                // Wide enough for "50.00", with its % after it.
                implicitWidth: 2 * Theme.size.touchTarget
                rightPadding: Theme.spacing.medium + percentSign.implicitWidth + Theme.spacing.tiny
                placeholderText: qsTr("0.5")
                text: root.customText
                validator: RegularExpressionValidator {
                    regularExpression: /[0-9]*([.][0-9]*)?/
                }
                textInput.horizontalAlignment: TextInput.AlignRight
                textInput.inputMethodHints: Qt.ImhFormattedNumbersOnly

                Accessible.name: qsTr("Custom slippage tolerance percent")
                // The text box is what takes focus.
                textInput.Accessible.name: customField.Accessible.name

                // Focus is on the text box inside the field: it gives it up.
                Keys.onEscapePressed: {
                    root.restoreCustomText();
                    customField.textInput.focus = false;
                }

                Connections {
                    target: customField.textInput
                    function onEditingFinished() { root.commitCustom() }
                    function onTextEdited() { root.customText = customField.text }
                }

                LogosText {
                    id: percentSign

                    anchors.right: parent.right
                    anchors.rightMargin: Theme.spacing.medium
                    anchors.verticalCenter: parent.verticalCenter
                    color: Theme.palette.textSecondary
                    font.pixelSize: Theme.typography.secondaryText
                    text: qsTr("%")
                }
            }
        }
    }
}
