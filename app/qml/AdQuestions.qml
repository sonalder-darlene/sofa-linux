// SPDX-License-Identifier: GPL-3.0-only
//
// The two questions about ad blocking Sofa asks once, after the search engine is chosen: whether to block more ads
// with EasyList and EasyPrivacy, and whether to keep the filter lists up to date. Both mean downloads from other
// sites, so Sofa asks before the first one. Back means "Not now"; either can be changed in Settings at any time,
// and a choice already made there is not asked again.

import QtQuick
import Sofa

Item {
    id: questions

    // Something to say in passing (a toast).
    signal say(string words)
    // Every question is answered: the focus goes back to the screen.
    signal done()

    // The question on screen: "stronger", "updates", "suggest" or "".
    property string current: ""
    // A question is on screen: the remote's keys belong to it, even over a page.
    readonly property bool asking: choice.visible
    // Stronger blocking was just switched on here, with automatic updates off and asked about earlier.
    property bool suggestUpdates: false

    // Asks the next question nobody answered yet; false when there is none (left).
    function ask() {
        if (choice.visible) {
            return true;
        }
        if (Session.value("stronger_asked") !== "true") {
            if (!JSON.parse(FilterLists.state()).strongerChosen) {
                askStronger();
                return true;
            }
            // Switched on some other way already: nothing to offer.
            Session.setValue("stronger_asked", "true");
        }
        if (Session.value("list_updates_asked") !== "true") {
            askUpdates();
            return true;
        }
        if (suggestUpdates) {
            suggestUpdates = false;
            askSuggestion();
            return true;
        }
        return false;
    }

    function askStronger() {
        current = "stronger";
        choice.ask(qsTr("Block more ads?"),
                   qsTr("Stronger ad blocking adds EasyList and EasyPrivacy: more ads, trackers and pop-ups blocked. Sofa downloads these two lists from easylist.to, which sees your IP address, and keeps them in memory.")
                   + "\n\n" + qsTr("You can change this any time in Settings."),
                   [{ text: qsTr("Turn on"), value: true }, { text: qsTr("Not now"), value: false }],
                   yes => questions.answerStronger(yes), 0);
    }

    function answerStronger(yes) {
        current = "";
        const updatesAsked = Session.value("list_updates_asked") === "true";
        Session.setValue("stronger_asked", "true");
        if (!yes) {
            return;
        }
        if (FilterLists.setStronger(true)) {
            say(qsTr("Downloading EasyList and EasyPrivacy…"));
        }
        // These two lists go stale within days: with automatic updates off by an earlier answer, suggest them.
        suggestUpdates = updatesAsked && Session.value("auto_update_lists") !== "true";
    }

    function askUpdates() {
        current = "updates";
        choice.ask(qsTr("Keep filter lists up to date?"),
                   qsTr("Sofa blocks ads and pop-ups with filter lists, and ad networks change their addresses all the time. Sofa can download the lists that are on again every few days, without cookies, from each list's address: GitHub for the built-in ones, easylist.to for EasyList and EasyPrivacy. Those sites see your IP address.")
                   + "\n\n" + qsTr("You can change this any time in Settings."),
                   [{ text: qsTr("Keep them up to date"), value: true }, { text: qsTr("Not now"), value: false }],
                   yes => questions.answerUpdates(yes), 0);
    }

    function askSuggestion() {
        current = "suggest";
        choice.ask(qsTr("Keep them up to date?"),
                   qsTr("EasyList and EasyPrivacy change every few days, as ad networks move. Turn on automatic list updates so they keep up?"),
                   [{ text: qsTr("Turn on"), value: true }, { text: qsTr("Not now"), value: false }],
                   yes => questions.answerUpdates(yes), 0);
    }

    function answerUpdates(yes) {
        current = "";
        Session.setValue("list_updates_asked", "true");
        Session.setValue("auto_update_lists", yes ? "true" : "false");
        FilterLists.checkDue(yes);
    }

    ChoiceDialog {
        id: choice
        // Back: not now, and not asked again.
        onCancelled: {
            if (questions.current === "stronger") {
                questions.answerStronger(false);
            } else if (questions.current !== "") {
                questions.answerUpdates(false);
            }
        }
        onClosed: Qt.callLater(() => {
            if (!questions.ask()) {
                questions.done();
            }
        })
    }
}
