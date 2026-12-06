// SPDX-License-Identifier: GPL-3.0-only
//
// Settings → Site filters: whole sites blocked by category (adult sites, gambling in three sizes, unsafe sites,
// drugs last, with its warning), the user's own lists, adding one by its address, and the sites let through from
// the block screen.

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI
import Sofa
import "words.js" as Words

BigscreenUI.ScrollablePage {
    id: screen

    // What SiteFilters.state() said last.
    property var lists: []
    property var allowed: []
    // What takes the focus back when a question closes: a list's id, or "add", "allowed".
    property string lastKey: ""

    readonly property var adult: lists.find(l => l.id === "site-adult") || null
    readonly property var gambling: lists.find(l => l.id === "site-gambling") || null
    readonly property var unsafe: lists.find(l => l.id === "site-unsafe") || null
    readonly property var drugs: lists.find(l => l.id === "site-drugs") || null
    readonly property var ownLists: lists.filter(l => !l.category)

    signal back()
    // Something to say in passing (a toast).
    signal say(string words)

    title: qsTr("Site filters")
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
        const state = JSON.parse(SiteFilters.state());
        lists = state.lists;
        allowed = state.allowed;
    }

    // Puts the focus on the row `lastKey` names; the first category when there is none.
    function focusKey() {
        if (!visible || choice.visible || text.visible) {
            return;
        }
        const own = ownLists.findIndex(l => l.id === lastKey);
        const row = lastKey === "site-gambling" ? gamblingRow : lastKey === "site-unsafe" ? unsafeRow
                  : lastKey === "site-drugs" ? drugsRow : lastKey === "add" ? addRow
                  : lastKey === "allowed" && allowedRow.visible ? allowedRow
                  : own >= 0 ? ownRows.itemAt(own) : adultRow;
        (row || adultRow).forceActiveFocus();
    }

    function sitesText(n) {
        return Words.count(n, qsTr("%n site"), qsTr("%n sites"));
    }

    // How long ago `then` was (milliseconds since 1970), in words that follow "Updated".
    function ago(then) {
        const minutes = Math.floor((Date.now() - then) / 60000);
        if (minutes < 60) {
            return Words.count(Math.max(1, minutes), qsTr("%n minute ago"), qsTr("%n minutes ago"));
        }
        const hours = Math.floor(minutes / 60);
        if (hours < 24) {
            return Words.count(hours, qsTr("%n hour ago"), qsTr("%n hours ago"));
        }
        const days = Math.floor(hours / 24);
        if (days === 1) {
            return qsTr("yesterday");
        }
        if (days < 7) {
            return Words.count(days, qsTr("%n day ago"), qsTr("%n days ago"));
        }
        return qsTr("on %1").arg(new Date(then).toLocaleDateString(Qt.locale(), Locale.ShortFormat));
    }

    // The line under a list: where it comes from (categories), `note`, and its state (downloading, how many sites,
    // when updated, what failed).
    function status(list, note) {
        let state = "";
        if (list.busy) {
            state = qsTr("Downloading…");
        } else if (!list.enabled) {
            state = list.error === "" ? "" : list.updated === 0 ? qsTr("Couldn't download the list. %1").arg(list.error)
                                                                : qsTr("Last update failed. %1").arg(list.error);
        } else {
            const when = list.error !== "" ? qsTr("Last update failed. %1").arg(list.error)
                       : list.updated > Date.now() - 60000 ? qsTr("Updated just now")
                       : list.updated > 0 ? qsTr("Updated %1").arg(ago(list.updated)) : "";
            state = when === "" ? sitesText(list.rules) : qsTr("%1 · %2").arg(sitesText(list.rules)).arg(when);
        }
        const parts = [];
        if (list.category) {
            parts.push(list.source);
        }
        if (note) {
            parts.push(note);
        }
        if (state !== "") {
            parts.push(state);
        } else if (!list.category) {
            parts.push(qsTr("Off"));
        }
        return parts.join(" · ");
    }

    // One press on a category: on or off; Drugs asks first.
    function switchCategory(list, confirm) {
        lastKey = list.id;
        if (list.busy) {
            refresh();
            return;
        }
        if (!list.enabled && confirm) {
            choice.ask(list.name, confirm, [{ text: qsTr("Turn on"), value: true }, { text: qsTr("Cancel"), value: false }],
                       yes => {
                if (yes) {
                    SiteFilters.setOn(list.id, true);
                }
                refresh();
            }, 0);
            refresh();
            return;
        }
        SiteFilters.setOn(list.id, !list.enabled);
        refresh();
    }

    // Whether a category's switch shows on: on, or being switched on.
    function isOn(list) {
        return list !== null && (list.enabled || list.busy);
    }

    function sizeName(size) {
        return size === 0 ? qsTr("Popular sites") : size === 1 ? qsTr("More sites") : qsTr("All known sites");
    }

    function askGambling() {
        const list = gambling;
        lastKey = "site-gambling";
        if (!list || list.busy) {
            return;
        }
        const current = list.enabled ? list.size + 1 : 0;
        choice.ask(qsTr("Gambling"), "", [
            { text: qsTr("Off"), value: -1 },
            { text: qsTr("Popular sites"), detail: qsTr("Mini · about 110,000 sites · about 1 MB of memory"), value: 0 },
            { text: qsTr("More sites (recommended)"), detail: qsTr("Medium · about 180,000 sites · about 1.5 MB of memory"), value: 1 },
            { text: qsTr("All known sites"), detail: qsTr("Full · about 630,000 sites · about 5 MB of memory; may be slow to update on cheap computers"), value: 2 }
        ], size => {
            if (size + 1 !== current) {
                SiteFilters.setGambling(size);
            }
            refresh();
        }, current);
    }

    // What can be done with one of the user's lists.
    function askList(list) {
        lastKey = list.id;
        const actions = [{ text: list.enabled ? qsTr("Turn off") : qsTr("Turn on"), value: "switch" },
                         { text: qsTr("Update"), value: "update", enabled: !list.busy },
                         { text: qsTr("Remove"), value: "remove" },
                         { text: qsTr("Cancel"), value: "" }];
        choice.ask(list.name, "", actions, action => {
            if (action === "switch") {
                if (FilterLists.setEnabled(list.id, !list.enabled)) {
                    screen.say(qsTr("Downloading the list…"));
                }
            } else if (action === "update") {
                screen.say(qsTr("Downloading the list…"));
                FilterLists.update(list.id);
            } else if (action === "remove") {
                FilterLists.remove(list.id);
            }
            refresh();
        }, 0);
    }

    function askAddress() {
        lastKey = "add";
        text.ask({
            title: qsTr("Add a list"),
            message: qsTr("A list of domains or a hosts file. Every site on it is blocked, pages and all:"),
            text: "https://",
            saveText: qsTr("Add"),
            address: true
        }, typed => {
            const problem = SiteFilters.add(typed);
            if (problem === "") {
                screen.say(qsTr("Downloading the list…"));
                refresh();
            }
            return problem;
        });
    }

    function askAllowed() {
        lastKey = "allowed";
        const options = allowed.map(site => ({ text: site, value: site }));
        options.push({ text: qsTr("Cancel"), value: "" });
        choice.ask(qsTr("Choose a site to block again"), "", options, site => {
            if (site !== "") {
                SiteFilters.blockAgain(site);
                screen.say(qsTr("%1 is blocked again").arg(site));
                refresh();
            }
        }, 0);
    }

    Connections {
        target: FilterLists
        enabled: screen.visible
        function onChanged() {
            screen.refresh();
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
            text: qsTr("Blocks whole sites by category, whether ad blocking is on or not. The lists come from their authors and miss some sites: a filter, not a guarantee. Each list is downloaded when you turn it on, and kept up to date with automatic list updates.")
        }

        BigscreenUI.SwitchDelegate {
            id: adultRow
            Layout.fillWidth: true
            visible: screen.adult !== null
            icon.name: "view-private"
            text: qsTr("Adult sites")
            description: screen.adult ? screen.status(screen.adult, "") : ""
            checked: screen.isOn(screen.adult)
            onActiveFocusChanged: if (activeFocus) screen.lastKey = "site-adult"
            onToggled: {
                screen.switchCategory(screen.adult, "");
                // The press flipped the switch by itself: it follows the list again.
                checked = Qt.binding(() => screen.isOn(screen.adult));
            }
        }
        SettingsRow {
            id: gamblingRow
            Layout.fillWidth: true
            visible: screen.gambling !== null
            icon.name: "games-highscores"
            text: qsTr("Gambling")
            description: screen.gambling ? screen.status(screen.gambling, "") : ""
            value: screen.gambling && (screen.gambling.enabled || screen.gambling.busy) && screen.gambling.size >= 0
                   ? screen.sizeName(screen.gambling.size) : qsTr("Off")
            onActiveFocusChanged: if (activeFocus) screen.lastKey = "site-gambling"
            onClicked: screen.askGambling()
        }
        BigscreenUI.SwitchDelegate {
            id: unsafeRow
            Layout.fillWidth: true
            visible: screen.unsafe !== null
            icon.name: "security-low"
            text: qsTr("Unsafe sites")
            description: screen.unsafe ? screen.status(screen.unsafe, qsTr("Fake download sites and malware")) : ""
            checked: screen.isOn(screen.unsafe)
            onActiveFocusChanged: if (activeFocus) screen.lastKey = "site-unsafe"
            onToggled: {
                screen.switchCategory(screen.unsafe, "");
                // The press flipped the switch by itself: it follows the list again.
                checked = Qt.binding(() => screen.isOn(screen.unsafe));
            }
        }
        BigscreenUI.SwitchDelegate {
            id: drugsRow
            Layout.fillWidth: true
            visible: screen.drugs !== null
            icon.name: "dialog-warning"
            text: qsTr("Drugs")
            description: screen.drugs ? screen.status(screen.drugs, qsTr("Updated rarely; also blocks some medicine information sites")) : ""
            checked: screen.isOn(screen.drugs)
            onActiveFocusChanged: if (activeFocus) screen.lastKey = "site-drugs"
            onToggled: {
                screen.switchCategory(screen.drugs, qsTr("This list is updated rarely, and it also blocks some sites about medicines and their effects.\n\nWhen it blocks a site you need, choose Allow this site on the block screen."));
                // The press flipped the switch by itself: it follows the list again.
                checked = Qt.binding(() => screen.isOn(screen.drugs));
            }
        }

        Kirigami.Heading {
            Layout.fillWidth: true
            Layout.topMargin: Kirigami.Units.largeSpacing
            level: 3
            text: qsTr("Your lists")
        }

        Repeater {
            id: ownRows
            model: screen.ownLists
            delegate: BigscreenUI.ButtonDelegate {
                Accessible.role: Accessible.Button
                Accessible.description: description
                required property var modelData
                Layout.fillWidth: true
                icon.name: modelData.enabled ? "checkbox" : "dialog-cancel"
                text: modelData.name
                description: screen.status(modelData, "")
                onActiveFocusChanged: if (activeFocus) screen.lastKey = modelData.id
                onClicked: screen.askList(modelData)
            }
        }

        BigscreenUI.ButtonDelegate {
            id: addRow
            Accessible.role: Accessible.Button
            Accessible.description: description
            Layout.fillWidth: true
            icon.name: "list-add"
            text: qsTr("Add a list")
            description: qsTr("A list of sites to block, by its address")
            onActiveFocusChanged: if (activeFocus) screen.lastKey = "add"
            onClicked: screen.askAddress()
        }
        SettingsRow {
            id: allowedRow
            Layout.fillWidth: true
            visible: screen.allowed.length > 0
            icon.name: "dialog-ok"
            text: qsTr("Allowed sites")
            description: Words.count(screen.allowed.length, qsTr("%n site you let through"), qsTr("%n sites you let through"))
            onActiveFocusChanged: if (activeFocus) screen.lastKey = "allowed"
            onClicked: screen.askAllowed()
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
