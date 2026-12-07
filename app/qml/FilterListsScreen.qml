// SPDX-License-Identifier: GPL-3.0-only
//
// Settings → Filter lists: the lists ad blocking works with. Each row is a list (OK asks what to do with it: switch
// it, download it again, go back to the built-in copy, remove it); under them automatic updates, adding a list by
// its address, and updating all of them.

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI
import Sofa
import "texts.js" as Texts

BigscreenUI.ScrollablePage {
    id: screen

    // What FilterLists.state() said last.
    property var lists: []
    property int rulesInUse: 0
    // "Update all lists" is at work.
    property bool updatingAll: false
    // Bumped to read the settings again.
    property int revision: 0
    // What takes the focus back when a question closes: a list's id, or "auto", "add", "all".
    property string lastKey: ""

    // `revision` is handed in as an argument: named in a comma expression it would not count as a dependency.
    readonly property bool autoUpdate: setting("auto_update_lists", revision) === "true"
    function setting(key, revision) {
        return Session.value(key);
    }

    signal back()
    // Something to say in passing (a toast).
    signal say(string words)

    title: qsTr("Filter lists")
    background: BigscreenUI.AmbientBackground {}

    BigscreenUI.BackHandler.enabled: visible
    BigscreenUI.BackHandler.onActivated: screen.back()

    function start() {
        lastKey = "";
        refresh();
        scrollToTop();
        Qt.callLater(focusKey);
    }

    function refresh() {
        const state = JSON.parse(FilterLists.state());
        lists = state.lists;
        rulesInUse = state.rules;
        if (!state.busy) {
            updatingAll = false;
        }
        revision++;
    }

    // Puts the focus on the row `lastKey` names; the first list when there is none.
    function focusKey() {
        if (!visible || choice.visible || text.visible) {
            return;
        }
        const index = lists.findIndex(l => l.id === lastKey);
        const row = lastKey === "auto" ? autoRow : lastKey === "add" ? addRow : lastKey === "all" ? allRow
                  : rows.itemAt(Math.max(0, index));
        (row || autoRow).forceActiveFocus();
    }

    function rulesText(n) {
        return qsTr("%n rule(s)", "", n);
    }

    // How long ago `then` was (milliseconds since 1970), in words that follow "Updated".
    function ago(then) {
        const minutes = Math.floor((Date.now() - then) / 60000);
        if (minutes < 60) {
            return qsTr("%n minute(s) ago", "", Math.max(1, minutes));
        }
        const hours = Math.floor(minutes / 60);
        if (hours < 24) {
            return qsTr("%n hour(s) ago", "", hours);
        }
        const days = Math.floor(hours / 24);
        if (days === 1) {
            return qsTr("yesterday");
        }
        if (days < 7) {
            return qsTr("%n day(s) ago", "", days);
        }
        return qsTr("on %1").arg(new Date(then).toLocaleDateString(Qt.locale(), Locale.ShortFormat));
    }

    function status(list) {
        const state = list.busy || (updatingAll && list.enabled && list.hasAddress) ? qsTr("Updating…")
                    : list.error !== "" ? qsTr("Last update failed. %1").arg(Texts.problem(list.error))
                    : list.updated > Date.now() - 60000 ? qsTr("Updated just now")
                    : list.updated > 0 ? qsTr("Updated %1").arg(ago(list.updated))
                    : list.bundled ? qsTr("Built in")
                    : list.rules === 0 ? qsTr("Not downloaded yet") : "";
        const count = list.enabled ? rulesText(list.rules) : qsTr("Off");
        const line = state === "" ? count : qsTr("%1 · %2").arg(count).arg(state);
        // EasyList and EasyPrivacy go stale within days.
        return list.stronger && !autoUpdate ? qsTr("%1 · %2").arg(line).arg(qsTr("Best with automatic updates")) : line;
    }

    // What can be done with one list.
    function askList(list) {
        lastKey = list.id;
        const actions = [{ text: list.enabled ? qsTr("Turn off") : qsTr("Turn on"), value: "switch" }];
        if (list.hasAddress) {
            actions.push({ text: qsTr("Update"), value: "update", enabled: !list.busy });
        }
        if (list.bundled && list.updated > 0) {
            actions.push({ text: qsTr("Use built-in"), value: "builtin" });
        }
        if (!list.bundled && !list.stronger) {
            actions.push({ text: qsTr("Remove"), value: "remove" });
        }
        actions.push({ text: qsTr("Cancel"), value: "" });
        choice.ask(list.name, "", actions, action => {
            if (action === "switch") {
                if (list.stronger) {
                    Session.setValue("stronger_asked", "true");
                }
                if (FilterLists.setEnabled(list.id, !list.enabled)) {
                    screen.say(qsTr("Downloading the list…"));
                }
            } else if (action === "update") {
                screen.say(qsTr("Downloading the list…"));
                FilterLists.update(list.id);
            } else if (action === "builtin") {
                FilterLists.useBuiltIn(list.id);
            } else if (action === "remove") {
                FilterLists.remove(list.id);
            }
        }, 0);
    }

    function askAddress() {
        lastKey = "add";
        text.ask({
            title: qsTr("Add a list"),
            message: qsTr("A hosts file, or a list in Adblock Plus or uBlock Origin format:"),
            text: "https://",
            saveText: qsTr("Add"),
            address: true
        }, typed => {
            const problem = FilterLists.add(typed);
            if (problem === "") {
                screen.say(qsTr("Downloading the list…"));
            }
            return Texts.problem(problem);
        });
    }

    function setAutoUpdate(on) {
        Session.setValue("auto_update_lists", on ? "true" : "false");
        Session.setValue("list_updates_asked", "true");
        FilterLists.checkDue(on);
        revision++;
    }

    Connections {
        target: FilterLists
        enabled: screen.visible
        function onChanged() {
            const focused = rows.count > 0 && lists.some((l, i) => rows.itemAt(i) && rows.itemAt(i).activeFocus);
            screen.refresh();
            // The rows were made again: the one that had the focus takes it back.
            if (focused) {
                Qt.callLater(screen.focusKey);
            }
        }
    }

    ColumnLayout {
        spacing: Kirigami.Units.smallSpacing
        BigscreenUI.KeyNavigationGroup.orientation: Qt.Vertical

        BigscreenUI.Label {
            Layout.fillWidth: true
            Layout.bottomMargin: Kirigami.Units.largeSpacing
            wrapMode: Text.WordWrap
            color: Kirigami.Theme.disabledTextColor
            text: qsTr("Ads, trackers and pop-ups are blocked on this computer with the lists that are on. Lists in hosts, Adblock Plus and uBlock Origin format all work. Sofa only contacts a list's address when you add or update it, or every few days with automatic updates.")
                  + " " + qsTr("%1.").arg(screen.rulesText(screen.rulesInUse))
        }

        Repeater {
            id: rows
            model: screen.lists
            delegate: BigscreenUI.ButtonDelegate {
                Accessible.role: Accessible.Button
                Accessible.description: description
                required property var modelData
                Layout.fillWidth: true
                icon.name: modelData.enabled ? "checkbox" : "dialog-cancel"
                text: modelData.name
                description: screen.status(modelData)
                onActiveFocusChanged: if (activeFocus) screen.lastKey = modelData.id
                onClicked: screen.askList(modelData)
            }
        }

        BigscreenUI.SwitchDelegate {
            id: autoRow
            Layout.fillWidth: true
            icon.name: "view-refresh"
            text: qsTr("Update filter lists automatically")
            description: qsTr("Every few days, for the lists that are on. Sofa downloads each from its address without cookies; those sites see your IP address.")
            checked: screen.autoUpdate
            onActiveFocusChanged: if (activeFocus) screen.lastKey = "auto"
            onToggled: screen.setAutoUpdate(checked)
        }
        BigscreenUI.ButtonDelegate {
            id: addRow
            Accessible.role: Accessible.Button
            Accessible.description: description
            Layout.fillWidth: true
            icon.name: "list-add"
            text: qsTr("Add a list")
            description: qsTr("A hosts file, or a list in Adblock Plus or uBlock Origin format, by its address")
            onActiveFocusChanged: if (activeFocus) screen.lastKey = "add"
            onClicked: screen.askAddress()
        }
        BigscreenUI.ButtonDelegate {
            id: allRow
            Accessible.role: Accessible.Button
            Accessible.description: description
            Layout.fillWidth: true
            icon.name: "download"
            text: qsTr("Update all lists")
            description: screen.updatingAll ? qsTr("Updating lists…") : qsTr("Downloads each list that is on again from its address")
            onActiveFocusChanged: if (activeFocus) screen.lastKey = "all"
            onClicked: {
                if (!screen.updatingAll && FilterLists.updateAll()) {
                    screen.updatingAll = true;
                }
            }
        }
    }

    ChoiceDialog {
        id: choice
        onClosed: if (!text.visible) Qt.callLater(screen.focusKey)
    }

    TextDialog {
        id: text
        onClosed: if (!choice.visible) Qt.callLater(screen.focusKey)
    }
}
