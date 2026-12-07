// SPDX-License-Identifier: GPL-3.0-only
//
// Keeps the filter lists going while the window is there: looks for lists due an automatic update (at start, when
// the window is shown again, and once an hour for a TV that stays on), and says how downloads the user asked for
// went.

import QtQuick
import Sofa
import "texts.js" as Texts

Item {
    id: watch

    // Whether the window is in sight.
    property bool windowShown: true

    // Something to say in passing (a toast).
    signal say(string words)
    // The lists in use changed: requests and pages follow the new ones.
    signal compiled()

    function check() {
        FilterLists.checkDue(Session.value("auto_update_lists") === "true");
    }

    // What to say about downloads that ended; "" for nothing.
    function news(purpose, lists) {
        const failed = lists.filter(l => l.error !== "");
        const first = lists[0];
        if (purpose === "all") {
            return failed.length === 0 ? qsTr("Lists updated")
                 : qsTr("%n list(s) could not be updated", "", failed.length);
        }
        if (purpose === "stronger") {
            return failed.length > 0 ? qsTr("List update failed. %1").arg(Texts.problem(failed[0].error)) : "";
        }
        if (!first) {
            return "";
        }
        if (purpose === "site") {
            // A Site filters list switched on: said only when its download failed (the switch went back).
            return first.error !== "" ? qsTr("List update failed. %1").arg(Texts.problem(first.error)) : "";
        }
        if (purpose === "siteAdd") {
            return first.error !== "" ? qsTr("Couldn't add the list. %1").arg(Texts.problem(first.error))
                 : qsTr("%1 added: %n site(s)", "", first.rules).arg(first.name);
        }
        if (purpose === "add") {
            return first.error !== "" ? qsTr("Couldn't add the list. %1").arg(Texts.problem(first.error))
                 : qsTr("%1 added: %n rule(s)", "", first.rules).arg(first.name);
        }
        return first.error !== "" ? qsTr("List update failed. %1").arg(Texts.problem(first.error))
             : qsTr("%1 updated: %n rule(s)", "", first.rules).arg(first.name);
    }

    onWindowShownChanged: if (windowShown) check()
    Component.onCompleted: {
        FilterLists.start();
        check();
    }

    Timer {
        interval: 60 * 60 * 1000
        repeat: true
        running: true
        onTriggered: watch.check()
    }

    Connections {
        target: FilterLists
        function onCompiled() {
            watch.compiled();
        }
        function onFinished(purpose, lists) {
            const words = watch.news(purpose, JSON.parse(lists));
            if (words !== "") {
                watch.say(words);
            }
        }
    }
}
