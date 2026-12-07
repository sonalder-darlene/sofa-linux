// SPDX-License-Identifier: GPL-3.0-only
//
// Settings, laid out as KDE's TV settings pages: the search engine, what Sofa opens at start, ad blocking, how long
// history is kept, and what this copy is. More settings come with the features they belong to.

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI
import Sofa
import "texts.js" as Texts

BigscreenUI.ScrollablePage {
    id: screen

    // The page in sight, offered as "the open page" for Open at start (never a private one); "" for none.
    property string openPage: ""
    // The row whose question is open, focused again when it closes.
    property Item lastRow: engineRow
    // Bumped to read the settings again.
    property int revision: 0

    // The parental PIN's pad (PinPad), from the window.
    property var pinPad: null

    signal chooseEngine()
    signal openDns()
    // A page of its own is asked for: "menu" (Menu buttons).
    signal pageRequested(string name)
    signal openLists()
    signal openSites()
    // Something to say in passing (a toast).
    signal say(string words)
    signal back()
    signal notify(string text)
    // The size of pages or Dark web pages changed.
    signal pageLookChanged()
    // Clear browsing data now was confirmed.
    signal clearRequested()
    // A settings backup was restored.
    signal restored()

    title: qsTr("Settings")
    background: BigscreenUI.AmbientBackground {}

    BigscreenUI.BackHandler.enabled: visible
    BigscreenUI.BackHandler.onActivated: screen.back()

    // Shows the screen with the row `focusKey` ("engine", "open", "adblock", "history", "about"; "" for the first) in
    // focus.
    function start(focusKey) {
        // What a web app's window changed meanwhile shows here too.
        Session.refresh();
        revision++;
        pageSwitches.refresh();
        const rows = { engine: engineRow, open: openRow, adblock: adBlockRow, dns: dnsRow, history: historyRow,
                       about: aboutRow, stronger: strongerRow, lists: listsRow };
        (rows[focusKey] || engineRow).forceActiveFocus();
        scrollToTop();
    }

    // Back from a page of its own: the row that opened it has the focus again, and its value is read again.
    function resume() {
        revision++;
        lastRow.forceActiveFocus();
    }

    // The setting `key` as it is now. A binding hands in `revision` so that it is read again when a setting changes:
    // a value that is only named and not used may not count as something the binding depends on.
    function setting(key, revision) {
        return Session.value(key);
    }

    // What a row says about an order of things: how many are hidden, else whether it is the user's own.
    function orderValue(info) {
        return info.hidden > 0 ? qsTr("%n hidden", "", info.hidden)
             : info.isDefault ? qsTr("Default") : qsTr("Your order");
    }

    readonly property string engineName: {
        revision;
        const engine = JSON.parse(Session.engines()).find(e => e.id === Session.value("search_engine"));
        return engine ? engine.name : qsTr("Not chosen yet (DuckDuckGo for now)");
    }
    readonly property string openAtStart: {
        revision;
        const open = Session.value("open_at_start");
        const page = Session.value("start_page");
        return open === "page" ? (page !== "" ? Session.label(page) : qsTr("A web page"))
             : open === "last" ? qsTr("Where I left off") : qsTr("Start page");
    }
    readonly property bool adBlock: setting("adblock", revision) === "true"
    // The main DNS service chosen, by its short name.
    readonly property string dnsName: {
        const main = setting("dns_main", revision);
        return main === "" ? qsTr("System DNS") : JSON.parse(Dns.describe(main)).name;
    }
    // The filter lists: {rules, stronger, …} (FilterLists.state).
    readonly property var filterLists: (revision, JSON.parse(FilterLists.state()))
    readonly property bool autoUpdateLists: setting("auto_update_lists", revision) === "true"
    // Site filters' row: Off, the lists that are on, or how many.
    readonly property string sitesValue: sitesOn(revision)
    function sitesOn(revision) {
        const on = JSON.parse(SiteFilters.state()).on;
        return on.length === 0 ? qsTr("Off") : on.length <= 2 ? on.map(l => Texts.siteList(l.category, l.name)).join(", ") : qsTr("%1 on").arg(on.length);
    }

    function setAutoUpdateLists(on) {
        Session.setValue("auto_update_lists", on ? "true" : "false");
        Session.setValue("list_updates_asked", "true");
        FilterLists.checkDue(on);
        revision++;
    }

    // EasyList and EasyPrivacy in one switch; they are downloaded when it is switched on.
    function setStronger(on) {
        // Chosen here either way: the first start doesn't offer it again.
        Session.setValue("stronger_asked", "true");
        if (FilterLists.setStronger(on)) {
            say(qsTr("Downloading EasyList and EasyPrivacy…"));
        }
        revision++;
        if (on && !autoUpdateLists) {
            // These lists change every few days, so switching them on suggests keeping them up to date.
            lastRow = strongerRow;
            choice.ask(qsTr("Keep them up to date?"),
                       qsTr("EasyList and EasyPrivacy change every few days, as ad networks move. Turn on automatic list updates so they keep up?"),
                       [{ text: qsTr("Turn on"), value: true }, { text: qsTr("Not now"), value: false }],
                       yes => {
                           if (yes) {
                               setAutoUpdateLists(true);
                           }
                       }, 0);
        }
    }

    // Settings → Keep history for: the stored value (days, -1 always, 0 never) and its name.
    readonly property var historyChoices: [
        { text: qsTr("7 days"), value: "7" },
        { text: qsTr("30 days"), value: "30" },
        { text: qsTr("90 days"), value: "90" },
        { text: qsTr("Always"), value: "-1" },
        { text: qsTr("Never"), detail: qsTr("Nothing is saved"), value: "0" }
    ]
    readonly property string historyDays: setting("history_days", revision)

    function askHistory() {
        choice.ask(qsTr("Keep history for"),
                   qsTr("Pages you visit stay in History, on this computer, for this long. Older ones are removed. Never: nothing is saved."),
                   historyChoices, value => {
            Session.setValue("history_days", value);
            Library.keepHistoryFor(Number(value));
            revision++;
        }, Math.max(0, historyChoices.findIndex(c => c.value === historyDays)), true);
    }

    readonly property string textZoom: setting("text_zoom", revision)
    readonly property bool darkPages: setting("dark_pages", revision) === "true"

    function askTextSize() {
        const sizes = JSON.parse(Core.textSizes()).map(size => ({ text: qsTr("%1%").arg(size), value: String(size) }));
        choice.ask(qsTr("Text size"), qsTr("How large pages are shown. Zoom in the menu changes one page from there."), sizes, value => {
            Session.setValue("text_zoom", value);
            revision++;
            screen.pageLookChanged();
        }, Math.max(0, sizes.findIndex(s => s.value === textZoom)), true);
    }

    readonly property var pointerSpeeds: [
        { text: qsTr("Slow"), value: "1" },
        { text: qsTr("Normal"), value: "2" },
        { text: qsTr("Fast"), value: "3" }
    ]
    readonly property string pointerSpeed: setting("cursor_speed", revision)
    readonly property string pointerSpeedName: (pointerSpeeds.find(s => s.value === pointerSpeed) || pointerSpeeds[1]).text

    function askPointerSpeed() {
        choice.ask(qsTr("Pointer speed"), "", pointerSpeeds, value => {
            Session.setValue("cursor_speed", value);
            revision++;
        }, Math.max(0, pointerSpeeds.findIndex(s => s.value === pointerSpeed)), true);
    }

    readonly property bool clearOnExit: setting("clear_on_exit", revision) === "true"

    function askClearNow() {
        choice.ask(qsTr("Clear browsing data now"),
                   qsTr("Delete cookies, site storage, cache, history, saved site icons and where you stopped videos? Bookmarks, Quick access, the sites you allowed in Site filters and web apps (with what they keep, such as sign-ins) are kept. Open pages load again."),
                   [{ text: qsTr("Clear"), value: true }, { text: qsTr("Cancel"), value: false }],
                   clear => {
            if (clear) {
                screen.clearRequested();
            }
        }, 1);
    }

    // Parental PIN: what it does and Choose a PIN while none is set; Change and Turn off once one is. Neither asks
    // for the PIN again: Settings were unlocked to get here.
    function askPin() {
        if (!Lock.active) {
            choice.ask(qsTr("Parental PIN"),
                       qsTr("Sofa will ask for a 4-digit PIN before anyone:\n\n• opens Settings\n• turns ad blocking off, for every site or for one\n• lets a site through Site filters\n• turns private browsing on\n• deletes History\n• imports bookmarks\n• sets a picture from a page as the start page background\n• adds or removes a web app\n\nIt can't stop anyone from using another app, changing this computer's settings or removing Sofa.\n\nForgot the PIN? The only way back is deleting the file %1 on this computer.").arg(Lock.filePath()),
                       [{ text: qsTr("Choose a PIN"), value: true }],
                       () => pinPad.choose(ok => {
                           pinRow.forceActiveFocus();
                           if (ok) {
                               // Settings stay open for the one who has just chosen the PIN.
                               Lock.open();
                               screen.notify(qsTr("Parental PIN is on"));
                           }
                       }));
            return;
        }
        choice.ask(qsTr("Parental PIN"), "", [
            { text: qsTr("Change the PIN"), value: "change" },
            { text: qsTr("Turn the PIN off"), value: "off" }
        ], value => {
            if (value === "off") {
                Lock.turnOff();
                screen.notify(qsTr("Parental PIN is off"));
            } else {
                pinPad.choose(ok => {
                    pinRow.forceActiveFocus();
                    if (ok) {
                        Lock.open();
                        screen.notify(qsTr("PIN changed"));
                    }
                });
            }
        });
    }

    // Settings → Play in…: where "Play in…" sends videos. The players are looked up each time the row is read: one
    // may be installed or removed while Sofa runs.
    readonly property string videoPlayerName: {
        const chosen = setting("video_player", revision);
        const players = JSON.parse(Players.installed());
        const player = players.find(p => p.id === chosen);
        return player ? player.name : chosen === "ask" ? qsTr("Ask every time")
             : players.length === 0 ? qsTr("No other video player is installed.") : qsTr("Not chosen yet");
    }

    function askVideoPlayer() {
        const chosen = Session.value("video_player");
        const options = JSON.parse(Players.installed()).map(p => ({ text: p.name, value: p.id }))
                            .concat([{ text: qsTr("Ask every time"), value: "ask" }]);
        choice.ask(qsTr("Play in…"), qsTr("The app videos are sent to."), options, value => {
            Session.setValue("video_player", value);
            revision++;
        }, Math.max(0, options.findIndex(o => o.value === chosen)), options.some(o => o.value === chosen));
    }

    function about() {
        const engine = JSON.parse(Session.engineInfo());
        choice.ask(qsTr("Sofa %1").arg(Core.version),
                    qsTr("A TV web browser for KDE Plasma Bigscreen. Sofa has no servers and no accounts of its own, and sends nothing about you anywhere. Bookmarks, history and settings stay on this computer.")
                    + "\n\n"
                    + qsTr("Web engine: Qt WebEngine on Qt %1, built from Chromium %2, with Chromium's security fixes up to version %3.")
                          .arg(engine.qt).arg(engine.chromium).arg(engine.fixes)
                    + "\n\n"
                    + qsTr("Sofa is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License, version 3. It comes with no warranty."),
                    [
                        { text: qsTr("OK"), value: "" },
                        { text: qsTr("Licence"), value: "licence" },
                        { text: qsTr("Third-party"), value: "notices" }
                    ], value => {
            // After the dialog has closed: one dialog at a time holds the keys.
            if (value === "licence") {
                Qt.callLater(() => reader.show(qsTr("Licence"), Core.licence()));
            } else if (value === "notices") {
                Qt.callLater(() => reader.show(qsTr("Third-party"), Core.notices()));
            }
        }, 0);
    }

    function askOpenAtStart() {
        const current = Session.value("open_at_start");
        const options = [
            { text: qsTr("Start page"), value: "home" },
            { text: qsTr("A web page"), detail: qsTr("The page you choose"), value: "page" },
            { text: qsTr("Where I left off"), detail: clearOnExit ? qsTr("Start page while \"Clear browsing data on exit\" is on") : qsTr("The tab that was in sight, if a page was. Never a private one."), value: "last" }
        ];
        choice.ask(qsTr("Open at start"), qsTr("What Sofa shows when it starts. Home in the menu always opens the start page."),
                   options, value => {
            if (value === "page") {
                askStartPage();
            } else {
                Session.setValue("open_at_start", value);
                revision++;
            }
        }, Math.max(0, options.findIndex(o => o.value === current)), true);
    }

    function askStartPage() {
        const page = Session.value("start_page");
        const offer = screen.openPage !== "" && screen.openPage !== page;
        text.ask({
            title: qsTr("A web page"),
            message: qsTr("The page Sofa opens at start."),
            text: page !== "" ? page : "https://",
            address: true,
            extraText: offer ? qsTr("Use the open page") : "",
            extraValue: screen.openPage
        }, typed => {
            const address = Session.webAddress(typed);
            if (address === "") {
                return qsTr("Type a web address, such as example.com.");
            }
            Session.setValue("start_page", address);
            Session.setValue("open_at_start", "page");
            revision++;
            return "";
        });
    }

    ColumnLayout {
        spacing: Kirigami.Units.smallSpacing
        BigscreenUI.KeyNavigationGroup.orientation: Qt.Vertical

        BigscreenUI.ButtonDelegate {
            id: engineRow
            Accessible.role: Accessible.Button
            Accessible.description: description
            Layout.fillWidth: true
            icon.name: "search"
            text: qsTr("Search engine")
            description: screen.engineName
            onClicked: {
                screen.lastRow = engineRow;
                screen.chooseEngine();
            }
        }
        BigscreenUI.ButtonDelegate {
            id: openRow
            Accessible.role: Accessible.Button
            Accessible.description: description
            Layout.fillWidth: true
            icon.name: "go-home"
            text: qsTr("Open at start")
            description: screen.openAtStart
            onClicked: {
                screen.lastRow = openRow;
                screen.askOpenAtStart();
            }
        }
        SettingsRow {
            id: menuRow
            icon.name: "view-list-icons"
            text: qsTr("Menu buttons")
            description: qsTr("Put the menu's buttons in your order and hide the ones you don't use")
            value: (screen.revision, screen.orderValue(JSON.parse(Arrange.list("menu", Session.value("menu_buttons")))))
            onClicked: {
                screen.lastRow = menuRow;
                screen.pageRequested("menu");
            }
        }
        SettingsRow {
            id: homeRow
            icon.name: "go-home"
            text: qsTr("Start page")
            description: qsTr("Put its rows and buttons in your order, hide the ones you don't use, and show more bookmarks")
            value: (screen.revision, screen.orderValue(JSON.parse(Arrange.home(Session.value("home_layout"), Session.value("most_visited") === "true"))))
            onClicked: {
                screen.lastRow = homeRow;
                screen.pageRequested("home");
            }
        }
        SettingsRow {
            id: backgroundRow
            icon.name: "preferences-desktop-wallpaper"
            text: qsTr("Start page background")
            description: qsTr("A colour, a gradient or your own picture")
            value: {
                screen.revision;
                const chosen = JSON.parse(Backdrop.read(Session.value("home_background"), Session.value("home_dim"), true));
                return chosen.kind === "theme" ? qsTr("Default") : chosen.kind === "picture" ? qsTr("Your picture")
                     : chosen.colors.length > 1 ? qsTr("Gradient") : qsTr("Colour");
            }
            onClicked: {
                screen.lastRow = backgroundRow;
                screen.pageRequested("background");
            }
        }
        SettingsRow {
            id: textSizeRow
            icon.name: "format-font-size-more"
            text: qsTr("Text size")
            description: qsTr("How large pages are shown")
            value: qsTr("%1%").arg(screen.textZoom)
            onClicked: {
                screen.lastRow = textSizeRow;
                screen.askTextSize();
            }
        }
        BigscreenUI.SwitchDelegate {
            id: darkPagesRow
            Layout.fillWidth: true
            icon.name: "color-management"
            text: qsTr("Dark web pages")
            description: qsTr("Darkens sites that don't have a dark theme")
            checked: screen.darkPages
            onToggled: {
                Session.setValue("dark_pages", checked ? "true" : "false");
                screen.revision++;
                screen.pageLookChanged();
            }
        }
        SettingsRow {
            id: pointerSpeedRow
            icon.name: "input-mouse"
            text: qsTr("Pointer speed")
            value: screen.pointerSpeedName
            onClicked: {
                screen.lastRow = pointerSpeedRow;
                screen.askPointerSpeed();
            }
        }
        BigscreenUI.SwitchDelegate {
            id: backKeyRow
            Layout.fillWidth: true
            icon.name: "go-previous"
            text: qsTr("Back key returns to the previous page")
            description: qsTr("When off, Back opens the menu, which has its own Back button")
            checked: screen.setting("back_goes_back", screen.revision) === "true"
            onToggled: {
                Session.setValue("back_goes_back", checked ? "true" : "false");
                screen.revision++;
            }
        }
        BigscreenUI.ButtonDelegate {
            id: playerRow
            Accessible.role: Accessible.Button
            Accessible.description: description
            Layout.fillWidth: true
            icon.name: "applications-multimedia"
            text: qsTr("Play in…")
            description: screen.videoPlayerName
            onClicked: {
                screen.lastRow = playerRow;
                screen.askVideoPlayer();
            }
        }
        BigscreenUI.SwitchDelegate {
            id: alwaysElsewhereRow
            Layout.fillWidth: true
            icon.name: "media-playback-start"
            text: qsTr("Always play in another app (experimental)")
            description: qsTr("In fullscreen, videos go to the \"Play in…\" app instead of playing here. Protected and short videos stay here. How well it works depends on the app and the site.")
            checked: screen.setting("force_external_player", screen.revision) === "true"
            onToggled: {
                Session.setValue("force_external_player", checked ? "true" : "false");
                screen.revision++;
            }
        }
        BigscreenUI.SwitchDelegate {
            id: adBlockRow
            Layout.fillWidth: true
            icon.name: screen.adBlock ? "security-high" : "security-low"
            text: qsTr("Block ads and trackers")
            checked: screen.adBlock
            onToggled: {
                Session.setValue("adblock", checked ? "true" : "false");
                screen.revision++;
            }
        }
        BigscreenUI.SwitchDelegate {
            id: strongerRow
            Layout.fillWidth: true
            icon.name: "security-high"
            text: qsTr("Stronger ad blocking")
            description: qsTr("Adds EasyList and EasyPrivacy: more ads, trackers and pop-ups blocked, and the empty boxes ads leave hidden. Uses more memory; best with automatic list updates.")
            checked: screen.filterLists.stronger
            onToggled: screen.setStronger(checked)
        }
        BigscreenUI.SwitchDelegate {
            id: autoUpdateRow
            Layout.fillWidth: true
            icon.name: "view-refresh"
            text: qsTr("Update filter lists automatically")
            description: qsTr("Every few days, for the lists that are on. Sofa downloads each from its address without cookies; those sites see your IP address.")
            checked: screen.autoUpdateLists
            onToggled: screen.setAutoUpdateLists(checked)
        }
        BigscreenUI.ButtonDelegate {
            id: listsRow
            Accessible.role: Accessible.Button
            Accessible.description: description
            Layout.fillWidth: true
            icon.name: "view-list-details"
            text: qsTr("Filter lists")
            description: qsTr("%n rule(s)", "", screen.filterLists.rules)
            onClicked: {
                screen.lastRow = listsRow;
                screen.openLists();
            }
        }
        SettingsRow {
            id: sitesRow
            Layout.fillWidth: true
            icon.name: "view-filter"
            text: qsTr("Site filters")
            value: screen.sitesValue
            onClicked: {
                screen.lastRow = sitesRow;
                screen.openSites();
            }
        }
        SettingsRow {
            id: pinRow
            icon.name: "object-locked"
            text: qsTr("Parental PIN")
            description: qsTr("Asks for a PIN before Settings open, blocking is turned off, private browsing starts, History is deleted, bookmarks are imported, a page's picture becomes the start page background or a web app is added or removed")
            value: Lock.active ? qsTr("On") : ""
            onClicked: {
                screen.lastRow = pinRow;
                screen.askPin();
            }
        }
        BigscreenUI.ButtonDelegate {
            id: dnsRow
            Accessible.role: Accessible.Button
            Accessible.description: description
            Layout.fillWidth: true
            icon.name: "network-server"
            text: qsTr("DNS")
            description: screen.dnsName
            onClicked: {
                screen.lastRow = dnsRow;
                screen.openDns();
            }
        }
        PageSwitches {
            id: pageSwitches
        }
        BigscreenUI.ButtonDelegate {
            id: historyRow
            Accessible.role: Accessible.Button
            Accessible.description: description
            Layout.fillWidth: true
            icon.name: "view-history"
            text: qsTr("Keep history for")
            description: (screen.historyChoices.find(c => c.value === screen.historyDays) || screen.historyChoices[2]).text
            onClicked: {
                screen.lastRow = historyRow;
                screen.askHistory();
            }
        }
        BigscreenUI.SwitchDelegate {
            id: clearOnExitRow
            Layout.fillWidth: true
            icon.name: "edit-clear-history"
            text: qsTr("Clear browsing data on exit")
            description: qsTr("Cookies, site storage, cache, history, where you stopped videos and the open tabs. Web apps keep theirs.")
            checked: screen.clearOnExit
            onToggled: {
                Session.setValue("clear_on_exit", checked ? "true" : "false");
                screen.revision++;
            }
        }
        BigscreenUI.ButtonDelegate {
            id: clearNowRow
            Accessible.role: Accessible.Button
            Accessible.description: description
            Layout.fillWidth: true
            icon.name: "edit-clear-all"
            text: qsTr("Clear browsing data now")
            onClicked: {
                screen.lastRow = clearNowRow;
                screen.askClearNow();
            }
        }
        BigscreenUI.ButtonDelegate {
            id: exportRow
            Accessible.role: Accessible.Button
            Accessible.description: description
            Layout.fillWidth: true
            icon.name: "document-export"
            text: qsTr("Export settings")
            description: qsTr("Saves your settings, filter lists, allowed sites, Quick access, bookmarks and web apps in a file, for another computer or after a reinstall")
            onClicked: {
                screen.lastRow = exportRow;
                transfer.exportSettings();
            }
        }
        BigscreenUI.ButtonDelegate {
            id: importRow
            Accessible.role: Accessible.Button
            Accessible.description: description
            Layout.fillWidth: true
            icon.name: "document-import"
            text: qsTr("Import settings")
            description: qsTr("From a file Sofa saved, on this computer or another one")
            onClicked: {
                screen.lastRow = importRow;
                transfer.importSettings();
            }
        }
        SettingsRow {
            id: supportRow
            icon.name: "emblem-favorite"
            text: qsTr("Support Sofa")
            description: qsTr("Donate with Bitcoin, Lightning, Monero, Zcash or Ethereum")
            onClicked: {
                screen.lastRow = supportRow;
                screen.pageRequested("support");
            }
        }
        BigscreenUI.ButtonDelegate {
            id: aboutRow
            Accessible.role: Accessible.Button
            Accessible.description: description
            Layout.fillWidth: true
            icon.name: "help-about"
            text: qsTr("About Sofa")
            description: qsTr("Version %1").arg(Core.version)
            onClicked: {
                screen.lastRow = aboutRow;
                screen.about();
            }
        }
    }

    Connections {
        target: FilterLists
        enabled: screen.visible
        function onChanged() {
            screen.revision++;
        }
    }

    ChoiceDialog {
        id: choice
        onClosed: if (screen.visible && !text.visible && !reader.visible) screen.lastRow.forceActiveFocus()
    }

    TextDialog {
        id: text
        onClosed: if (screen.visible && !choice.visible) screen.lastRow.forceActiveFocus()
    }

    // Export settings and Import settings.
    SettingsTransfer {
        id: transfer
        host: screen
        onSay: words => screen.say(words)
        onRestored: {
            screen.revision++;
            pageSwitches.refresh();
            screen.pageLookChanged();
            screen.restored();
        }
    }

    // The licence and the third-party notices, from About.
    LongTextDialog {
        id: reader
        onClosed: if (screen.visible) screen.lastRow.forceActiveFocus()
    }
}
