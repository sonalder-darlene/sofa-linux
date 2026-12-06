// SPDX-License-Identifier: GPL-3.0-only
//
// The start page, on KDE's TV rails: a top bar (the search button and the main buttons) over rows of cards: Quick
// access (the user's own tiles), Most visited (from History, not in private browsing) and Bookmarks (the top level's
// folders, then its newest bookmarks, and "All bookmarks" when they don't all fit). Everything comes from this
// computer. Up and Down between rows keep the focus near the same place across. The rows and the buttons come in the
// order chosen in Settings → Start page, without the ones hidden there; Bookmarks takes up to four lines.

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI
import Sofa
import "words.js" as Words

BigscreenUI.Page {
    id: page

    property bool privateMode: false
    // Asks for the parental PIN before `action` runs (the window's withPin).
    property var guard: (title, stay, action) => action()
    // Something is downloading: the Downloads button says so.
    property bool downloading: false

    signal openUrl(string url)
    signal search()
    signal openBookmarks(int folder)
    signal openHistory()
    signal togglePrivate()
    // Something to say in passing (a toast).
    signal say(string words)
    signal openDownloads()
    signal openSettings()
    signal exitRequested()
    signal tileHeld(var tile)
    signal addTile()
    // A web app's card: OK starts it, OK held asks what to do with it.
    signal launchApp(string id)
    signal appHeld(var app)
    // Back on the start page (when no tile is being carried).
    signal backPressed()
    // A keyboard typed `text` here: a search or address starts with it.
    signal typed(string text)

    // The page as arranged in Settings → Start page (Arrange.home), read again by refresh().
    property var layout: ({ rows: "", buttons: "", bookmarkRows: 1, bookmarkSlots: 12, perRow: 12 })
    // The buttons after the search button, in the user's order: their ids.
    property var buttonOrder: []
    // Bookmarks cards on the start page: twelve to a line.
    readonly property int bookmarkSlots: layout.bookmarkSlots

    property var tiles: []
    property var apps: []
    property var mostVisited: []
    property var bookmarkCards: []
    // The Quick access tile being carried with Left and Right, or -1.
    property int movingTile: -1
    // The card that opened something, by row and key, focused again when the start page comes back.
    property var opened: null

    Accessible.role: Accessible.Pane
    Accessible.name: qsTr("Start page")

    BigscreenUI.BackHandler.enabled: visible
    BigscreenUI.BackHandler.onActivated: {
        if (movingTile >= 0) {
            drop();
        } else {
            backPressed();
        }
    }

    // A letter, digit or sign typed with a keyboard anywhere here starts a search with it (the cards don't take
    // typed text). Space stays the cards' OK; shortcuts (Ctrl, Alt, Meta) are left alone.
    Keys.onPressed: event => {
        const text = event.text;
        if (movingTile < 0 && text.length === 1 && text > " " && text !== "\x7f"
                && !(event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier))) {
            event.accepted = true;
            typed(text);
        }
    }

    // What Settings → Start page arranges: {rows: [{id, icon, label}], buttons: [{id, icon, label}]}.
    function slots() {
        return {
            rows: railsById.filter(r => r.rail.title !== "").map(r => ({ id: r.id, icon: r.icon, label: r.rail.title })),
            buttons: Object.keys(buttonKinds).map(id => ({ id: id, icon: buttonKinds[id].icon, label: buttonKinds[id].name }))
        };
    }

    // The top buttons there are, by the id each is arranged under.
    readonly property var buttonKinds: ({
        bookmarks: { icon: "bookmarks", name: qsTr("Bookmarks"), label: qsTr("Bookmarks") },
        history: { icon: "view-history", name: qsTr("History"), label: qsTr("History") },
        downloads: { icon: "folder-download", name: qsTr("Downloads"), label: downloading ? qsTr("Downloading…") : qsTr("Downloads") },
        private: { icon: "view-private", name: qsTr("Private browsing"), label: privateMode ? qsTr("Private: on") : qsTr("Private") },
        adblock: { icon: adBlock ? "security-high" : "security-low", name: qsTr("Ad blocker"),
                   label: adBlock ? qsTr("Ad blocking on") : qsTr("Ad blocking off") },
        settings: { icon: "settings-configure", name: qsTr("Settings"), label: qsTr("Settings") },
        exit: { icon: "window-close-symbolic", name: qsTr("Exit Sofa"), label: qsTr("Exit") }
    })

    function pressButton(id) {
        switch (id) {
        case "bookmarks": openBookmarks(0); break;
        case "history": openHistory(); break;
        case "downloads": openDownloads(); break;
        case "private": togglePrivate(); break;
        case "adblock": toggleAdBlock(); break;
        case "settings": openSettings(); break;
        case "exit": exitRequested(); break;
        }
    }

    // Reads the arrangement and puts the rows and buttons in its order.
    function arrange() {
        layout = JSON.parse(Arrange.home(Session.value("home_layout"), Session.value("most_visited") === "true"));
        // A hidden Private button still shows while private browsing is on: it is the way out.
        buttonOrder = JSON.parse(Arrange.list("buttons", layout.buttons)).entries
            .filter(e => (e.shown || (e.id === "private" && privateMode)) && buttonKinds[e.id] !== undefined).map(e => e.id);
        const shown = JSON.parse(Arrange.list("rows", layout.rows)).entries;
        const ordered = [];
        for (const entry of shown) {
            for (const r of railsById.filter(r => r.id === entry.id)) {
                r.rail.shownByUser = entry.shown;
                ordered.push(r.rail);
            }
        }
        if (ordered.length !== railOrder.length || ordered.some((r, i) => r !== railOrder[i])) {
            railOrder = ordered;
            rails.rails = [top].concat(ordered);
        }
    }

    // Whether ads and trackers are blocked (the Settings switch); read again with each refresh.
    property bool adBlock: true

    // The "Ad blocker" button: the same switch as Settings → Block ads and trackers. Turning it off asks for the
    // parental PIN when one is set.
    function toggleAdBlock() {
        if (adBlock) {
            guard(qsTr("Turn ad blocking off"), false, () => setAdBlock(false));
        } else {
            setAdBlock(true);
        }
    }

    function setAdBlock(on) {
        Session.setValue("adblock", on ? "true" : "false");
        adBlock = Session.value("adblock") === "true";
        say(adBlock ? qsTr("Ad and tracker blocking is on") : qsTr("Ad and tracker blocking is off"));
    }

    function refresh() {
        arrange();
        backdrop.revision++;
        adBlock = Session.value("adblock") === "true";
        const t = JSON.parse(Library.tiles());
        tiles = !quickRow.shownByUser ? [] : t.map(s => ({ kind: "site", id: s.id, title: s.title, url: s.url, holdable: true }))
                 .concat([{ kind: "add", id: -1, title: qsTr("Add site"), icon: "list-add" }]);
        apps = !appsRow.shownByUser ? [] : JSON.parse(WebApps.list())
            .map(a => ({ kind: "app", id: a.id, title: a.name, url: a.url, iconFile: a.icon, holdable: true }));
        mostVisited = privateMode || !mostRow.shownByUser ? [] : JSON.parse(Library.mostVisited(10))
            .map(s => ({ kind: "site", id: s.id, title: s.title, url: s.url }));
        const b = JSON.parse(Library.startBookmarks(bookmarkSlots));
        let cards = b.folders.map(f => ({
            kind: "folder", id: f.id, title: f.title, icon: "folder",
            detail: folderDetail(f.folders, f.bookmarks)
        })).concat(b.bookmarks.map(s => ({ kind: "site", id: s.id, title: s.title, url: s.url })));
        if (b.total > bookmarkSlots) {
            cards = cards.slice(0, bookmarkSlots - 1);
            cards.push({ kind: "all", id: 0, title: qsTr("All bookmarks"), icon: "bookmarks" });
        } else {
            cards = cards.slice(0, bookmarkSlots);
        }
        bookmarkCards = bookmarkRow.shownByUser ? cards : [];
    }

    function folderDetail(folders, bookmarks) {
        if (folders === 0 && bookmarks === 0) {
            return qsTr("Empty");
        }
        const parts = [];
        if (folders > 0) {
            parts.push(Words.count(folders, qsTr("%n folder"), qsTr("%n folders")));
        }
        if (bookmarks > 0) {
            parts.push(Words.count(bookmarks, qsTr("%n bookmark"), qsTr("%n bookmarks")));
        }
        return parts.join(", ");
    }

    // The rails by the id each is arranged under (the lines of Bookmarks move together), and in the user's order.
    readonly property var railsById: [
        { id: "quick_access", icon: "go-home", rail: quickRow },
        { id: "apps", icon: "applications-other", rail: appsRow },
        { id: "most_visited", icon: "view-history", rail: mostRow },
        { id: "bookmarks", icon: "bookmarks", rail: bookmarkRow },
        { id: "bookmarks", icon: "bookmarks", rail: bookmarkRow2 },
        { id: "bookmarks", icon: "bookmarks", rail: bookmarkRow3 },
        { id: "bookmarks", icon: "bookmarks", rail: bookmarkRow4 }
    ]
    property var railOrder: [quickRow, appsRow, mostRow, bookmarkRow, bookmarkRow2, bookmarkRow3, bookmarkRow4]
    // The rows that have cards, top to bottom.
    readonly property var rows: railOrder.filter(r => r.count > 0)

    // Focus when the start page is shown: the card that opened the page, else the first card. It waits for the rails
    // to take their new cards (a rail with none is taken off the page until it has some).
    function focusFirst() {
        Qt.callLater(focusNow);
    }

    function focusNow() {
        if (opened) {
            const r = opened.row;
            if (r.count > 0) {
                focusIndex(r, Math.min(opened.index, r.count - 1));
                opened = null;
                return;
            }
            opened = null;
        }
        if (rows.length > 0) {
            focusIndex(rows[0], 0);
        } else {
            searchButton.forceActiveFocus();
        }
    }

    function focusIndex(row, i) {
        row.currentIndex = Math.max(0, Math.min(i, row.count - 1));
        row.forceActiveFocus();
    }

    // Focus the card of `row` nearest to `sceneX` (the middle of what had the focus above or below).
    function focusNear(row, sceneX) {
        let best = 0;
        let bestDistance = Infinity;
        for (let i = 0; i < row.count; i++) {
            const item = row.view.itemAtIndex(i);
            if (!item) {
                continue;
            }
            const d = Math.abs(item.mapToItem(null, item.width / 2, 0).x - sceneX);
            if (d < bestDistance) {
                bestDistance = d;
                best = i;
            }
        }
        focusIndex(row, best);
    }

    function middleOf(item) {
        return item ? item.mapToItem(null, item.width / 2, 0).x : 0;
    }

    function open(row, item, index) {
        opened = { row: row, index: index };
        if (item.kind === "site") {
            openUrl(item.url);
        } else if (item.kind === "folder") {
            openBookmarks(item.id);
        } else if (item.kind === "all") {
            openBookmarks(0);
        } else if (item.kind === "add") {
            addTile();
        } else if (item.kind === "app") {
            launchApp(item.id);
        }
    }

    function moveRow(from, delta) {
        if (movingTile >= 0) {
            return;
        }
        const i = rows.indexOf(from) + delta;
        if (i < 0) {
            searchButton.forceActiveFocus();
        } else if (i < rows.length) {
            focusNear(rows[i], middleOf(from.currentItem));
        }
    }

    function startMoving(tileId) {
        const i = tiles.findIndex(t => t.id === tileId);
        if (i >= 0) {
            movingTile = i;
            focusIndex(quickRow, i);
        }
    }

    // Left or Right while a tile is carried: it swaps places with its neighbour ("Add site" stays last).
    function carry(to) {
        if (to < 0 || to >= tiles.length - 1) {
            return;
        }
        const t = tiles.slice();
        const moved = t.splice(movingTile, 1)[0];
        t.splice(to, 0, moved);
        tiles = t;
        movingTile = to;
        focusIndex(quickRow, to);
    }

    function drop() {
        Library.reorderTiles(JSON.stringify(tiles.filter(t => t.kind === "site").map(t => t.id)));
        movingTile = -1;
    }

    // An app added or removed (here or from a page's menu) shows at once.
    Connections {
        target: WebApps
        function onChanged() {
            if (page.visible) {
                page.refresh();
            }
        }
    }

    // As chosen in Settings → Start page background; freed of its picture while a page is in front.
    background: StartBackground {
        id: backdrop
        privateMode: page.privateMode
        showing: page.visible
    }

    // In a small window the top buttons show only their icons, so they all fit.
    readonly property bool compact: width < Kirigami.Units.gridUnit * 80

    component TopButton: BigscreenUI.Button {
        property string label
        // A switch (Private, Ad blocker) is read under its name with its state, which is said again when it changes.
        // (The button's own checked state isn't passed on: it isn't checkable, OK runs an action.)
        property bool toggle: false
        property string toggleName
        Layout.alignment: Qt.AlignVCenter
        flat: true
        text: page.compact ? "" : label
        Accessible.name: toggle ? (checked ? qsTr("%1: on") : qsTr("%1: off")).arg(toggleName) : label
    }

    component CardRail: BigscreenUI.ContentRail {
        id: rail
        // False for a row hidden in Settings → Start page: it then gets no cards.
        property bool shownByUser: true
        Keys.onUpPressed: page.moveRow(rail, -1)
        Keys.onDownPressed: page.moveRow(rail, 1)
        // Read as a list named by its title (the lines of Bookmarks under the first one's).
        Accessible.role: Accessible.List
        Accessible.name: title
    }

    component Card: SiteCard {
        required property var modelData
        required property int index
        title: modelData.title
        url: modelData.url || ""
        detail: modelData.detail || ""
        iconName: modelData.icon || ""
        iconFile: modelData.iconFile || ""
        holdable: modelData.holdable === true
    }

    BigscreenUI.RailView {
        id: rails
        anchors.fill: parent
        anchors.topMargin: page.contentMargins.top - topMargin
        bottomMargin: page.contentMargins.bottom
        focus: true

        FocusScope {
            id: top
            implicitHeight: topColumn.implicitHeight + Kirigami.Units.gridUnit

            ColumnLayout {
                id: topColumn
                x: page.contentMargins.left
                width: parent.width - x - page.contentMargins.right
                spacing: Kirigami.Units.gridUnit

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.gridUnit
                    BigscreenUI.KeyNavigationGroup.orientation: Qt.Horizontal
                    Keys.onDownPressed: if (page.rows.length > 0) page.focusNear(page.rows[0], page.middleOf(page.Window.activeFocusItem))

                    Image {
                        Layout.alignment: Qt.AlignVCenter
                        source: "qrc:/sofa/icon.svg"
                        sourceSize.width: Kirigami.Units.iconSizes.huge
                        sourceSize.height: Kirigami.Units.iconSizes.huge
                        Accessible.ignored: true
                    }

                    BigscreenUI.ButtonDelegate {
                        id: searchButton
                        Layout.fillWidth: true
                        Layout.minimumWidth: Kirigami.Units.gridUnit * 14
                        Layout.maximumWidth: Kirigami.Units.gridUnit * 30
                        focus: true
                        icon.name: page.privateMode ? "view-private" : "search"
                        text: qsTr("Search or type a web address")
                        Accessible.role: Accessible.Button
                        textFont.pixelSize: BigscreenUI.Units.headingFontPixelSize
                        onClicked: page.search()
                    }

                    Repeater {
                        model: page.buttonOrder

                        delegate: TopButton {
                            required property string modelData
                            objectName: modelData
                            icon.name: page.buttonKinds[modelData].icon
                            label: page.buttonKinds[modelData].label
                            toggle: modelData === "private" || modelData === "adblock"
                            toggleName: page.buttonKinds[modelData].name
                            checked: modelData === "private" && page.privateMode
                                     || modelData === "adblock" && page.adBlock
                            onClicked: page.pressButton(modelData)
                        }
                    }
                }

                BigscreenUI.Label {
                    Layout.fillWidth: true
                    visible: page.privateMode
                    text: qsTr("Private browsing: no history is kept, and cookies and site data are erased when you leave it.")
                    wrapMode: Text.Wrap
                    color: Kirigami.Theme.disabledTextColor
                }
            }
        }

        CardRail {
            id: quickRow
            title: qsTr("Quick access")
            model: page.tiles
            delegate: Card {
                moving: index === page.movingTile
                onClicked: page.movingTile < 0 ? page.open(quickRow, modelData, index) : page.drop()
                onHeld: page.tileHeld(modelData)
                Keys.onLeftPressed: event => {
                    event.accepted = page.movingTile >= 0;
                    if (event.accepted) page.carry(page.movingTile - 1);
                }
                Keys.onRightPressed: event => {
                    event.accepted = page.movingTile >= 0;
                    if (event.accepted) page.carry(page.movingTile + 1);
                }
            }
        }

        CardRail {
            id: appsRow
            title: qsTr("Apps")
            model: page.apps
            delegate: Card {
                onClicked: page.open(appsRow, modelData, index)
                onHeld: page.appHeld(modelData)
            }
        }

        CardRail {
            id: mostRow
            title: qsTr("Most visited")
            model: page.mostVisited
            delegate: Card {
                onClicked: page.open(mostRow, modelData, index)
            }
        }

        CardRail {
            id: bookmarkRow
            title: qsTr("Bookmarks")
            model: page.bookmarkCards.slice(0, page.layout.perRow)
            delegate: Card {
                onClicked: page.open(bookmarkRow, modelData, index)
            }
        }

        // The further lines of Bookmarks, under the one title.
        CardRail {
            id: bookmarkRow2
            Accessible.name: bookmarkRow.title
            model: page.bookmarkCards.slice(page.layout.perRow, page.layout.perRow * 2)
            delegate: Card {
                onClicked: page.open(bookmarkRow2, modelData, index)
            }
        }
        CardRail {
            id: bookmarkRow3
            Accessible.name: bookmarkRow.title
            model: page.bookmarkCards.slice(page.layout.perRow * 2, page.layout.perRow * 3)
            delegate: Card {
                onClicked: page.open(bookmarkRow3, modelData, index)
            }
        }
        CardRail {
            id: bookmarkRow4
            Accessible.name: bookmarkRow.title
            model: page.bookmarkCards.slice(page.layout.perRow * 3, page.layout.perRow * 4)
            delegate: Card {
                onClicked: page.open(bookmarkRow4, modelData, index)
            }
        }
    }
}
