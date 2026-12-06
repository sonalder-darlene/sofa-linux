// SPDX-License-Identifier: GPL-3.0-only
//
// Settings' page switches: cookies, third-party cookies, Global Privacy Control, JavaScript and autoplay. Each row
// saves its setting and tells `Switches`, which makes the web engine and the open pages follow at once.
//
// A Repeater, so the rows it makes sit in the column it is put in, beside that column's other rows: the remote
// moves through them as through any row there.

import QtQuick
import QtQuick.Layouts
import org.kde.bigscreen.ui as BigscreenUI
import Sofa

Repeater {
    id: rows

    // Bumped to read the settings again.
    property int revision: 0
    // Asks before cookies are turned off.
    property ChoiceDialog question: ChoiceDialog {
        parent: rows.parent
        onClosed: {
            const row = rows.itemAt(0);
            if (row && row.visible) {
                row.forceActiveFocus();
            }
        }
    }

    function isOn(key) {
        revision;
        return Session.value(key) === "true";
    }

    function turn(key, on) {
        Session.setValue(key, on ? "true" : "false");
        Switches.switched(key, on);
        revision++;
    }

    // Reads the settings again (the screen is shown).
    function refresh() {
        revision++;
    }

    // Turning cookies off signs the user out everywhere: asked first, and they stay on unless the answer is yes.
    function askCookiesOff() {
        question.ask(qsTr("Cookies"),
                     qsTr("Without cookies you'll be signed out of sites and won't be able to sign in. Turn cookies off?"),
                     [{ text: qsTr("Turn off"), value: true }, { text: qsTr("Keep on"), value: false }],
                     off => {
            if (off) {
                rows.turn("cookies", false);
            }
        }, 1);
    }

    model: [
        { key: "cookies", icon: "preferences-web-browser-cookies", text: qsTr("Cookies"),
          description: qsTr("Needed to stay signed in to sites") },
        { key: "block_3p_cookies", icon: "preferences-web-browser-cookies", text: qsTr("Block third-party cookies"),
          description: qsTr("Stops embedded content from tracking you across sites") },
        { key: "send_gpc", icon: "view-private", text: qsTr("Global Privacy Control"),
          description: qsTr("Asks sites not to sell or share your data. Off by default: few browsers send it, so it can make you easier to recognise. Do Not Track is never sent.") },
        { key: "javascript", icon: "text-x-script", text: qsTr("JavaScript"),
          description: qsTr("Many sites don't work without it") },
        { key: "autoplay", icon: "media-playback-start", text: qsTr("Autoplay media"),
          description: qsTr("Let videos and sound start without a click") }
    ]

    BigscreenUI.SwitchDelegate {
        id: row

        required property var modelData

        Layout.fillWidth: true
        icon.name: modelData.icon
        text: modelData.text
        description: modelData.description
        checked: rows.isOn(modelData.key)
        onToggled: {
            const on = checked;
            // The switch shows the setting, not the press: it follows once the setting changed.
            checked = Qt.binding(() => rows.isOn(row.modelData.key));
            if (!on && modelData.key === "cookies") {
                rows.askCookiesOff();
            } else {
                rows.turn(modelData.key, on);
            }
        }
    }
}
