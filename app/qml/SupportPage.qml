// SPDX-License-Identifier: GPL-3.0-only
//
// Settings → Support Sofa: the coins Sofa can be given, each with its address as a QR code to scan with a phone's
// wallet. The row in focus shows its code. Sofa sends nothing anywhere: the page only shows pictures and text.

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI
import Sofa

BigscreenUI.Page {
    id: page

    readonly property var coins: JSON.parse(Core.coins())
    readonly property var names: ({
        btc: qsTr("Bitcoin (BTC), silent payment"),
        lightning: qsTr("Bitcoin Lightning"),
        xmr: qsTr("Monero (XMR)"),
        zec: qsTr("Zcash (ZEC), shielded (Ironwood)"),
        eth: qsTr("Ethereum (ETH)")
    })
    readonly property var notes: ({
        btc: qsTr("It needs a wallet that pays silent payment addresses."),
        lightning: qsTr("It is a Lightning address, which any Lightning wallet can pay."),
        zec: qsTr("It needs a wallet updated for Zcash's Ironwood upgrade.")
    })
    // The coin whose code shows: the one in focus.
    property int current: 0
    readonly property var coin: coins[current] || { id: "", address: "", short: "" }

    readonly property real listWidth: Math.min(Kirigami.Units.gridUnit * 36, width * 0.42)

    signal back()

    title: qsTr("Support Sofa")
    background: BigscreenUI.AmbientBackground {}

    BigscreenUI.BackHandler.enabled: visible
    BigscreenUI.BackHandler.onActivated: page.back()

    function start() {
        current = 0;
        const first = rows.itemAt(0);
        if (first) {
            first.forceActiveFocus();
        }
    }

    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: page.contentMargins.left
        anchors.rightMargin: page.contentMargins.right
        anchors.bottomMargin: page.contentMargins.bottom
        spacing: Kirigami.Units.gridUnit * 3

        ColumnLayout {
            Layout.minimumWidth: page.listWidth
            Layout.preferredWidth: page.listWidth
            Layout.maximumWidth: page.listWidth
            Layout.alignment: Qt.AlignTop
            spacing: Kirigami.Units.smallSpacing

            BigscreenUI.Label {
                Layout.fillWidth: true
                Layout.bottomMargin: Kirigami.Units.largeSpacing
                wrapMode: Text.Wrap
                text: qsTr("Sofa is free, with no ads and no tracking. If you'd like to help it along, pick a coin and scan its code with the wallet app on your phone. Sofa sends nothing anywhere: the donation goes from your wallet straight to the address.")
                color: Kirigami.Theme.disabledTextColor
            }
            Repeater {
                id: rows
                model: page.coins

                delegate: BigscreenUI.ButtonDelegate {
                    required property var modelData
                    required property int index
                    Accessible.role: Accessible.Button
                    Accessible.description: description
                    Layout.fillWidth: true
                    objectName: modelData.id
                    text: page.names[modelData.id] || modelData.id
                    description: modelData.short
                    onActiveFocusChanged: if (activeFocus) page.current = index
                    Keys.onUpPressed: if (index > 0) rows.itemAt(index - 1).forceActiveFocus()
                    Keys.onDownPressed: if (index < rows.count - 1) rows.itemAt(index + 1).forceActiveFocus()
                }
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.alignment: Qt.AlignTop
            spacing: Kirigami.Units.largeSpacing

            BigscreenUI.Label {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                text: page.names[page.coin.id] || ""
                type: BigscreenUI.Label.Title
                wrapMode: Text.Wrap
            }
            // Dark on white with a quiet border, whatever the theme: what a phone's camera reads best.
            Rectangle {
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: Kirigami.Units.gridUnit * 18
                Layout.preferredHeight: width
                color: "white"
                radius: Kirigami.Units.cornerRadius

                Image {
                    anchors.fill: parent
                    anchors.margins: Kirigami.Units.gridUnit
                    source: page.coin.id !== "" ? "qrc:/sofa/donate/" + page.coin.id + ".png" : ""
                    fillMode: Image.PreserveAspectFit
                    // One pixel a square in the file: scaled without blur.
                    smooth: false
                    Accessible.role: Accessible.Graphic
                    Accessible.name: qsTr("QR code of the %1 address").arg(page.names[page.coin.id] || "")
                }
            }
            BigscreenUI.Label {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WrapAnywhere
                text: page.coin.address
                font.family: "monospace"
                type: BigscreenUI.Label.Small
            }
            BigscreenUI.Label {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: qsTr("Scan the code with your phone's wallet app.") + (page.notes[page.coin.id] ? " " + page.notes[page.coin.id] : "")
                color: Kirigami.Theme.disabledTextColor
            }
        }
    }
}
