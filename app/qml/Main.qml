// SPDX-License-Identifier: GPL-3.0-only
//
// The browser window. It holds the tabs (each a page of its own, loaded only while it is in sight or seen lately),
// the start page, Sofa's screens (search, bookmarks, history, settings) and the menu over a page.
//
// Keys, as Plasma Bigscreen's remote support sends them (a TV remote through CEC, a game pad):
//   on a page: arrows and OK drive the pointer; Back or Menu opens Sofa's menu; Home opens the start page;
//              Page Up / Page Down (Channel up / down) scroll a screen
//   on Sofa's screens: arrows move the focus, OK picks, OK held or Menu lists actions, Back goes back
//   F11 switches between a window and full screen.
//
// A page out of sight (another tab, or the start page over it) is frozen: its scripts and media stop, so it can
// neither be heard nor open anything behind Sofa's screens. Tabs out of sight past the few kept loaded (by the
// computer's memory) and any out of sight for ten minutes are unloaded; their address and back list stay.

import QtQuick
import QtQuick.Templates as T
import QtWebEngine
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI
import Sofa
import "texts.js" as Texts

T.ApplicationWindow {
    id: root

    // KDE's TV look: the window's colours, and Bigscreen's colour scheme outside Plasma (Plasma's own inside it).
    Kirigami.Theme.colorSet: Kirigami.Theme.Window
    Kirigami.Theme.inherit: false
    // Never read: naming the singleton is what creates it, and creating it applies Bigscreen's colour scheme.
    readonly property QtObject colorSchemes: BigscreenUI.ColorSchemeManager

    required property WebEngineProfile profile
    required property QtObject host
    // Sends Custom DNS's own questions (DnsScreen).
    required property QtObject doh
    required property string startUrl
    required property bool startFullScreen
    // Whether the window was a window (not full screen) when a page last asked for full screen.
    property bool windowedBeforePage: false

    // "start", "page", "search", "bookmarks", "history", "settings" or "setup".
    property string screen: "start"
    // Where Back goes from a screen: the screens it was opened from.
    property var screenTrail: []
    property bool menuShown: false
    // Whether the arrows drive the pointer on the page in sight: off on the sites where Pointer in the menu turned it
    // off (the arrows go to the page there).
    property int pointerRevision: 0
    readonly property bool pointerOn: pointerHere(currentUrl, pointerRevision)
    function pointerHere(url, revision) {
        return !PointerSites.keysToPage(url);
    }

    // Tabs: one side for normal browsing, one for private browsing (as on Android, never side by side).
    property bool privateMode: false
    property QtObject privateProfile: null
    // The views waiting for a blank window's address (catchWindow), so private browsing can end theirs.
    property var catchers: []
    // id → {id, url, title, view (a WebEngineView or null while unloaded), private}
    property var tabs: ({})
    property int nextTabId: 1
    property int currentId: -1
    // Bumped whenever a tab changes, so bindings that read `tabs` follow.
    property int revision: 0
    readonly property TabOrder order: privateMode ? privateOrder : normalOrder
    readonly property var currentTab: (revision, tabs[currentId] || null)
    // Each reads `revision`: `currentTab` stays the same object while its fields change.
    readonly property string currentUrl: (revision, currentTab ? currentTab.url : "")
    readonly property var currentView: (revision, currentTab ? currentTab.view : null)
    // The pointer over the page (a page view tells it whether its press found a link).
    readonly property Item pointerView: pointer
    // How many pages out of sight stay loaded on this computer.
    readonly property int liveKeep: Session.liveBackground()
    property double lastBackOnStart: 0
    // How pages are shown (Settings): their size as a zoom every page starts with, and whether sites without a dark
    // theme are darkened.
    property real pageZoom: Core.pageZoom(Session.value("text_zoom"))
    property bool darkPages: Session.value("dark_pages") === "true"
    // A web app's own window (`--app`): {id, name, url}, else null. One tab with the app's site, no start page, no
    // session or history kept, a shorter menu.
    readonly property var webApp: WebApps.current() !== "" ? JSON.parse(WebApps.current()) : null
    readonly property bool appMode: webApp !== null

    // Anything Sofa asks over the page or the start page: while one is up the arrows and OK belong to it.
    readonly property bool dialogOpen: playIn.asking || downloadList.asking || linkMenu.visible || tabMenu.visible || tileDialog.visible || tileMenu.visible
                                       || siteBlock.shown || pinPad.visible
                                       || engineNotice.visible || pageChoice.visible || pageText.visible
                                       || adQuestions.asking
    // The question a page asked that is on screen: what answers the engine's request (called with whether the user
    // agreed, and the text typed), and the page it came from. Always answered: when the dialog closes, or when the
    // page goes.
    property var pageAnswer: null
    property var pageAnswerView: null
    // The last Back tried to leave a text field and the field kept the focus (a frame that is an editor, a page that
    // takes the focus back): the next Back opens the menu instead of trying again.
    property bool fieldStuck: false

    title: appMode ? webApp.name : (revision, currentTab && currentTab.title !== "" && screen === "page" ? currentTab.title + " — Sofa" : "Sofa")
    width: Kirigami.Units.gridUnit * 64
    height: Kirigami.Units.gridUnit * 36
    color: Kirigami.Theme.backgroundColor

    TabOrder {
        id: normalOrder
    }
    TabOrder {
        id: privateOrder
    }

    // The remote's keys go to the pointer while a page is in front with nothing over it, and to Sofa's video
    // controls while that page is in full screen.
    Binding {
        target: root.host
        property: "remoteKeys"
        value: root.screen === "page" && !root.menuShown && !root.dialogOpen && root.currentView !== null
               && (root.currentView.isFullScreen || root.pointerOn || pointer.scrollMode)
               && !findBar.activeFocus
    }

    // Back, Menu and Home stay Sofa's on a site where the arrows go to the page.
    Binding {
        target: root.host
        property: "ownKeys"
        value: root.screen === "page" && !root.menuShown && !root.dialogOpen && root.currentView !== null
               && !findBar.activeFocus
    }

    // The media keys are Sofa's while a page is in front: its video controls answer them.
    Binding {
        target: root.host
        property: "mediaKeys"
        value: root.screen === "page" && !root.menuShown && !root.dialogOpen && root.currentView !== null
    }

    // The screen stays awake while a video plays on the page in front, and rests again when it stops.
    Binding {
        target: root.host
        property: "keepAwake"
        value: root.currentView !== null && root.currentView.video.playing
               && root.currentView.video.keepsAwake(root.screen === "page", root.host.windowShown)
    }

    // No second pointer on screen: the system's hides while the remote drives Sofa's over a page, until a real
    // pointer is used again.
    Binding {
        target: root.host
        property: "hideCursor"
        value: pointer.driving && pageLayer.visible && root.pointerOn
    }

    // Where ad blocking is on changed: the page script that takes trap links off pages learns it, for the pages
    // loaded from now on (a site's switch reloads its page).
    Connections {
        target: Session
        function onAdBlockChanged() {
            root.host.setPageScript(Session.pageScript());
        }
    }

    Connections {
        target: root.host
        // A press that may reach the page in front: its tab's pop-up rules count it.
        function onPressed() {
            if (root.screen === "page" && root.currentView) {
                root.currentView.guard.press();
                // Into a text field or out of one: a keyboard's Return then goes to the page, or not.
                pointer.checkTyping();
            }
        }
        // Back from Bigscreen's home (or wherever the window was hidden): the page in sight takes the keys again.
        function onWindowShownChanged() {
            root.lockForAbsence(root.host.windowShown);
            if (root.host.windowShown && root.screen === "page" && !root.menuShown && !root.dialogOpen && root.currentView) {
                root.currentView.forceActiveFocus();
            }
        }
        // Another launch (a link from another app, the launcher) handed over an address, or asked for the window.
        function onOpenRequested(text) {
            root.raise();
            root.requestActivate();
            // A web app opens only its own site; a second launch just brings it up.
            if (text === "" || root.appMode) {
                return;
            }
            const url = text.toLowerCase().startsWith("file:") ? text : Session.resolveAddress(text);
            if (url === "") {
                return;
            }
            // In a tab of its own, unless the tab in sight is empty or no tab fits, as on Android.
            root.selectTabForPage();
            root.openInCurrent(url);
        }
        function onRemoteKey(key, pressed) {
            // A page in full screen: the keys are its video controls' (Home and Menu stay Sofa's).
            if (key !== Qt.Key_Menu && key !== Qt.Key_HomePage && videoLayer.key(key, pressed)) {
                return;
            }
            if (key === Qt.Key_Back || key === Qt.Key_Escape) {
                if (pressed) root.pageBack();
            } else if (key === Qt.Key_Menu) {
                if (pressed) root.openMenu();
            } else if (key === Qt.Key_HomePage) {
                if (pressed) root.goHome();
            } else if (key === Qt.Key_Forward) {
                if (pressed) root.pageForward();
            } else {
                pointer.key(key, pressed);
            }
        }
        // A held remote key repeated: in full screen, OK's repeats tell a hold from a remote that sends OK once.
        function onRemoteKeyRepeated(key) {
            videoLayer.keyRepeated(key);
        }
        // A media key of the remote or a keyboard, for the video of the page in front.
        function onMediaKey(key, pressed, repeat) {
            if (!repeat && root.currentView) {
                root.currentView.video.mediaKey(key, pressed);
            }
        }
        // A mouse, touchpad or a pad's stick: Sofa's pointer steps aside until the next arrow.
        function onRealPointer(x, y) {
            pointer.realUsed(x, y);
            videoLayer.realPointerUsed();
        }
    }

    // --- Tabs ------------------------------------------------------------------------------------------------------

    // Adds a tab for `url` ("" for an empty one) after `after` (-1: at the end); its id, or -1 when the side is full.
    function addTab(url, after) {
        const id = nextTabId;
        if (!order.add(id, after)) {
            return -1;
        }
        nextTabId++;
        // `quiet`: the tab's first load is Sofa's own (a tab brought back at start), not a visit the user made.
        tabs[id] = { id: id, url: url, title: "", view: null, private: privateMode, quiet: false };
        revision++;
        return id;
    }

    // The page of `tab`, made the first time it is needed.
    function viewOf(tab) {
        if (!tab.view) {
            tab.view = pageComponent.createObject(pageLayer, {
                main: root,
                tabId: tab.id,
                zoomFactor: root.pageZoom,
                profile: tab.private ? root.privateProfile : root.profile
            });
            if (tab.url !== "") {
                tab.view.quietLoad = tab.quiet;
                tab.view.url = tab.url;
            }
            tab.quiet = false;
            revision++;
        }
        return tab.view;
    }

    function selectTab(id) {
        if (!tabs[id]) {
            return;
        }
        if (id !== currentId) {
            leaveFullScreen(currentView);
            fieldStuck = false;
            siteBlock.dismiss();
        }
        order.select(id);
        currentId = id;
        revision++;
        trimTabs();
        scheduleSave();
    }

    // Brings the tab in sight onto the screen: its page if it has one, else the start page.
    function showCurrent() {
        if (currentTab && currentTab.url !== "") {
            showPage();
        } else {
            showStart();
        }
    }

    function showPage() {
        if (!currentTab || currentTab.url === "") {
            showStart();
            return;
        }
        const view = viewOf(currentTab);
        screenTrail = [];
        menuShown = false;
        screen = "page";
        view.wake();
        view.forceActiveFocus();
        scheduleSave();
    }

    function showStart() {
        // A web app has no start page: its first page instead.
        if (appMode) {
            if (currentTab && currentTab.url !== "") {
                showPage();
            } else {
                openInCurrent(webApp.url);
            }
            return;
        }
        menuShown = false;
        screenTrail = [];
        screen = "start";
        startPage.privateMode = privateMode;
        startPage.refresh();
        startPage.focusFirst();
        scheduleSave();
    }

    // Opens `url` in the tab in sight (the start page's cards, a search, a bookmark).
    function openInCurrent(url) {
        if (url === "") {
            return;
        }
        if (!currentTab) {
            const id = addTab("", -1);
            selectTab(id);
        }
        const tab = currentTab;
        tab.url = url;
        tab.title = "";
        tab.quiet = false;
        const view = viewOf(tab);
        view.url = url;
        revision++;
        showPage();
    }

    // A tab for `url` beside the one in sight, shown ("" gives an empty tab, which shows the start page).
    function openInNewTab(url) {
        const id = addTab(url, currentId);
        if (id < 0) {
            notify(qsTr("Up to 10 tabs: close one to open another"));
            return;
        }
        selectTab(id);
        showPage();
    }

    function newTab() {
        openInNewTab("");
    }

    // Selects the tab a page is to go in (an address from another app, "Open at start"): a new one beside the tab in
    // sight, unless that one is empty or no tab fits, in which case it is the one in sight.
    function selectTabForPage() {
        if (currentUrl !== "" && !order.isFull()) {
            selectTab(addTab("", currentId));
        }
    }

    function closeTabs(ids) {
        let next = -1;
        for (const id of ids) {
            const tab = tabs[id];
            if (!tab) {
                continue;
            }
            if (tab.view) {
                leaveFullScreen(tab.view);
                dropPageRequest(tab.view);
                tab.view.destroy();
            }
            delete tabs[id];
            next = order.remove(id);
        }
        if (next < 0) {
            next = addTab("", -1);
        }
        currentId = -1;
        selectTab(next);
        showCurrent();
    }

    function askCloseTabs(id) {
        const ids = order.order();
        const options = [{ text: qsTr("Close tab"), value: "this" }];
        if (ids.length > 1) {
            options.push({ text: qsTr("Close other tabs"), value: "others" });
            options.push({ text: qsTr("Close all tabs"), value: "all" });
        }
        const tab = tabs[id];
        tabMenu.ask(tab && tab.title !== "" ? tab.title : qsTr("Tab"), "", options, value => {
            if (value === "this") {
                closeTabs([id]);
            } else if (value === "others") {
                closeTabs(ids.filter(t => t !== id));
            } else {
                closeTabs(ids);
            }
        });
    }

    // Unloads the pages out of sight that the rules say go (past the few most recent, or out of sight ten minutes).
    function trimTabs() {
        const live = order.order().filter(id => id !== currentId && tabs[id] && tabs[id].view
                                                      && tabs[id].view.lifecycleState !== WebEngineView.LifecycleState.Discarded);
        for (const id of order.toUnload(liveKeep, live)) {
            const view = tabs[id].view;
            if (!view.visible) {
                view.lifecycleState = WebEngineView.LifecycleState.Discarded;
            }
        }
        const still = live.filter(id => tabs[id].view.lifecycleState !== WebEngineView.LifecycleState.Discarded);
        const wait = order.nextRest(still);
        if (wait >= 0) {
            restTimer.interval = wait + 1000;
            restTimer.restart();
        } else {
            restTimer.stop();
        }
    }

    Timer {
        id: restTimer
        onTriggered: root.trimTabs()
    }

    // --- Private browsing -----------------------------------------------------------------------------------------

    function togglePrivate() {
        if (privateMode) {
            leavePrivate();
        } else {
            withPin(qsTr("Turn private browsing on"), false, enterPrivate);
        }
    }

    function enterPrivate() {
        const profile = host.newPrivateProfile();
        if (!profile) {
            notify(qsTr("Private browsing can't start: the web engine would keep its data"));
            return;
        }
        privateProfile = profile;
        // The normal tabs are unloaded while private browsing is on; they come back with their history after.
        for (const id of normalOrder.order()) {
            const view = tabs[id].view;
            if (view) {
                view.lifecycleState = WebEngineView.LifecycleState.Discarded;
            }
        }
        privateMode = true;
        // Choices made in private browsing are kept in memory only, and start afresh with each session.
        Session.forgetPrivateChoices();
        const id = addTab("", -1);
        currentId = -1;
        selectTab(id);
        showStart();
        notify(qsTr("Private browsing is on"));
    }

    function leavePrivate() {
        for (const id of privateOrder.order()) {
            const tab = tabs[id];
            if (tab && tab.view) {
                leaveFullScreen(tab.view);
                dropPageRequest(tab.view);
                tab.view.destroy();
            }
            delete tabs[id];
            privateOrder.remove(id);
        }
        downloadList.forgetPrivate();
        // Windows a private page opened blank go with it.
        for (const catcher of catchers.filter(c => c.profile === privateProfile)) {
            catcher.destroy();
        }
        // The profile goes once its pages are gone: with it go the session's cookies, storage and cache. One still
        // waiting from a session just before goes at once: its pages went then.
        if (endProfile.profile) {
            endProfile.stop();
            endProfile.triggered();
        }
        endProfile.profile = privateProfile;
        endProfile.restart();
        privateProfile = null;
        privateMode = false;
        Session.forgetPrivateChoices();
        currentId = -1;
        const back = normalOrder.current();
        selectTab(back >= 0 ? back : addTab("", -1));
        showStart();
        notify(qsTr("Private browsing is off: its cookies and site data are erased"));
    }

    Timer {
        id: endProfile
        property QtObject profile: null
        interval: 500
        onTriggered: {
            root.host.endPrivateProfile(profile);
            profile = null;
        }
    }

    // --- Clearing browsing data ------------------------------------------------------------------------------------

    // Clear browsing data now (Settings): history and the places where videos were stopped go, and browsing moves to
    // a new, empty web profile, so cookies, site storage, the cache and saved site icons are gone at once. The tabs
    // stay; their pages load again in the new profile when they are next shown. Private browsing keeps its own
    // profile, which ends with it.
    function clearBrowsingData() {
        const fresh = host.newSavedProfile(Session.nextProfile());
        if (!fresh) {
            return;
        }
        Library.clearHistory();
        Resume.clear();
        for (const id of normalOrder.order()) {
            const tab = tabs[id];
            if (tab && tab.view) {
                leaveFullScreen(tab.view);
                dropPageRequest(tab.view);
                tab.view.destroy();
                tab.view = null;
            }
            if (tab) {
                // Loading again is Sofa's doing, not a visit for the history just cleared.
                tab.quiet = true;
            }
        }
        for (const catcher of catchers.filter(c => c.profile === profile)) {
            catcher.destroy();
        }
        endSaved.profiles = endSaved.profiles.concat([profile]);
        endSaved.restart();
        profile = fresh;
        revision++;
        notify(qsTr("Browsing data cleared"));
    }

    // A cleared profile goes once its pages are gone; its folders are removed a little after that, when the engine
    // has let go of them (and again when Sofa closes or starts, should that be too early).
    Timer {
        id: endSaved
        property var profiles: []
        interval: 500
        onTriggered: {
            for (const old of profiles) {
                root.host.endSavedProfile(old);
            }
            profiles = [];
            removeCleared.restart();
        }
    }
    Timer {
        id: removeCleared
        interval: 5000
        onTriggered: Session.removeOldProfiles()
    }

    // --- Screens and keys -----------------------------------------------------------------------------------------

    function openScreen(name) {
        if (screen !== name) {
            screenTrail.push(screen);
        }
        menuShown = false;
        screen = name;
        scheduleSave();
    }

    function screenBack() {
        const previous = screenTrail.pop();
        if (previous === "page") {
            showPage();
        } else if (previous === undefined || previous === "start") {
            showStart();
        } else {
            screen = previous;
            focusScreen();
        }
    }

    function focusScreen() {
        if (screen === "bookmarks") bookmarksScreen.load(bookmarksScreen.folderId, -1);
        else if (screen === "history") historyScreen.start();
        else if (screen === "settings") settingsScreen.resume();
        else if (screen === "dns") dnsScreen.start();
        else if (screen === "downloads") downloadsScreen.start();
        else if (screen === "start") startPage.focusFirst();
    }

    function goHome() {
        // Home in a web app closes it, as on a TV's other apps.
        if (appMode) {
            quit();
            return;
        }
        showStart();
    }

    function openMenu() {
        if (screen !== "page") {
            return;
        }
        pointer.reset();
        menu.bookmarked = Library.isBookmarked(currentUrl);
        menu.webPage = Session.isWebUrl(currentUrl);
        menu.adBlockOn = Session.value("adblock") === "true" && !Session.adBlockOffHere(currentUrl);
        menu.blocked = currentView !== null ? currentView.countBlocked() : 0;
        // Shown only after a block, and then the menu opens on it.
        menu.allowPending = currentView !== null && currentView.guard.pending() !== "";
        if (menu.allowPending) {
            menu.lastFocused = "allowOnce";
        } else if (appMode && !(currentView && currentView.canGoBack)) {
            // On a web app's first page the menu opens on Close app: Back, then OK leaves it.
            menu.lastFocused = "home";
        }
        menuShown = true;
        menu.show();
    }

    function closeMenu() {
        menuShown = false;
        if (currentView) {
            currentView.forceActiveFocus();
        }
    }

    // Back on a page: leave a text field (the on-screen keyboard goes with it), then full screen, then scroll mode,
    // then the page before this one when Settings say Back returns to it, else Sofa's menu.
    function pageBack() {
        // Find in page first: its marks go with it.
        if (findBar.showing) {
            findBar.close();
            return;
        }
        const editing = currentView && (host.typing || host.editing());
        if (!editing) {
            fieldStuck = false;
        }
        if (editing && fieldStuck) {
            // Leaving the field didn't work last time: Back is not trapped in it.
            fieldStuck = false;
            host.typing = false;
            openMenu();
        } else if (editing) {
            host.typing = false;
            currentView.leaveField();
            fieldCheck.restart();
        } else if (currentView && currentView.isFullScreen) {
            currentView.fullScreenCancelled();
        } else if (pointer.scrollMode) {
            pointer.setScrollMode(false);
        } else if (currentView && currentView.canGoBack && (appMode || Session.value("back_goes_back") === "true")) {
            currentView.goBack();
        } else {
            openMenu();
        }
    }

    // A moment after Back tried to leave a field: still in it means it can't be left that way.
    Timer {
        id: fieldCheck
        interval: 400
        onTriggered: root.fieldStuck = root.currentView !== null && root.host.editing()
    }

    // Watch, from the menu or a play key.
    function watch() {
        watcher.start();
    }

    function openDownloads() {
        openScreen("downloads");
        downloadsScreen.start();
    }

    // "Play in…": the page's video goes to another player; `bySelf` when no button was pressed for it.
    function playElsewhere(bySelf) {
        playIn.start(bySelf);
    }

    // Ends a page's full screen and gives the window back its mode, now: the page may be about to go (its tab
    // closed, another one or another screen in front), and then nothing would tell the window.
    function leaveFullScreen(view) {
        if (!view || !view.isFullScreen) {
            return;
        }
        view.fullScreenCancelled();
        if (windowedBeforePage) {
            windowedBeforePage = false;
            showNormal();
        }
    }

    onScreenChanged: {
        fieldStuck = false;
        if (screen !== "page") {
            leaveFullScreen(currentView);
            findBar.close();
        }
        // Browsing is back in sight: Settings and History ask for the parental PIN again.
        if (screen === "page" || screen === "start") {
            Lock.close();
        }
    }

    // Back and Forward a page, for a keyboard (Alt+Left, Alt+Right) and a remote's or pad's Forward.
    function pageHistory(forward) {
        const view = screen === "page" ? currentView : null;
        if (view && (forward ? view.canGoForward : view.canGoBack)) {
            forward ? view.goForward() : view.goBack();
        }
    }

    function pageForward() {
        pageHistory(true);
    }

    // The next tab (`steps` 1) or the one before (-1) in the strip, going round at the ends.
    function stepTab(steps) {
        const id = order.neighbour(steps);
        if (id >= 0 && id !== currentId) {
            selectTab(id);
            showCurrent();
        }
    }

    // Zoom from the keyboard, as the menu's buttons do, with a notice since nothing else shows it.
    function keyZoom(action) {
        if (!currentView) {
            return;
        }
        menuAction(action);
        notify(qsTr("Zoom %1 %").arg(Math.round(currentView.zoomFactor * 100)));
    }

    // Back on the start page: the page behind it; else close an empty tab next to others (a New tab nobody used);
    // else press Back again within a moment to leave Sofa.
    function backOnStart() {
        if (currentTab && currentTab.url !== "") {
            showPage();
        } else if (order.count() > 1) {
            closeTabs([currentId]);
        } else {
            const now = Date.now();
            if (now - lastBackOnStart < 2500) {
                quit();
            } else {
                notify(qsTr("Press Back again to leave Sofa"));
            }
            lastBackOnStart = now;
        }
    }

    function menuAction(name) {
        const view = currentView;
        switch (name) {
        case "home": goHome(); break;
        case "watch": closeMenu(); watch(); break;
        case "playIn": closeMenu(); playElsewhere(false); break;
        case "downloads": openDownloads(); break;
        case "back": if (view && view.canGoBack) { view.goBack(); closeMenu(); } break;
        case "forward": if (view && view.canGoForward) { view.goForward(); closeMenu(); } break;
        case "reload": if (view) { view.loading ? view.stop() : view.reload(); closeMenu(); } break;
        case "find": closeMenu(); findBar.open(); break;
        case "scroll": if (view) { closeMenu(); pointer.setScrollMode(true); } break;
        case "address":
            openScreen("search");
            searchScreen.start(currentUrl);
            break;
        case "newTab": newTab(); break;
        case "bookmark":
            if (Session.isWebUrl(currentUrl)) {
                menu.bookmarked = Library.toggleBookmark(currentTab.title, currentUrl);
                notify(menu.bookmarked ? qsTr("Bookmarked") : qsTr("Bookmark removed"));
            }
            break;
        case "app": addAsApp(); break;
        case "pin":
            if (Session.isWebUrl(currentUrl)) {
                Library.addTile(currentTab.title, currentUrl);
                notify(qsTr("Added to the start page"));
            }
            break;
        case "bookmarks":
            openScreen("bookmarks");
            bookmarksScreen.start(0);
            break;
        case "history":
            openScreen("history");
            historyScreen.start();
            break;
        case "adblock": toggleAdBlockHere(); break;
        case "allowOnce": allowOnce(); break;
        case "pointer":
            // For the site in sight, kept until Pointer is pressed there again.
            if (Session.isWebUrl(currentUrl) && PointerSites.set(currentUrl, pointerOn)) {
                pointerRevision++;
                notify(pointerOn ? qsTr("Pointer is back for this site")
                                 : qsTr("Keys now go straight to this site. Use the menu to bring the pointer back."));
                closeMenu();
            }
            break;
        case "zoomOut": if (view) view.zoomFactor = Math.max(0.25, Math.round((view.zoomFactor - 0.1) * 10) / 10); break;
        case "zoomIn": if (view) view.zoomFactor = Math.min(5, Math.round((view.zoomFactor + 0.1) * 10) / 10); break;
        case "zoomReset": if (view) view.zoomFactor = pageZoom; break;
        case "settings": openSettings(); break;
        }
    }

    // Add as app: the page in sight becomes a web app, with a launcher on the TV's home screen and a card in the
    // start page's Apps row. Its manifest and icon are fetched the way Sofa fetches its own files. Not from private
    // browsing; asks for the parental PIN when one is set.
    function addAsApp() {
        const view = currentView;
        if (!view || privateMode || !Session.isWebUrl(currentUrl)) {
            return;
        }
        withPin(qsTr("Add as app"), false, () => {
            closeMenu();
            view.runJavaScript(WebApps.reportScript(), WebEngineScript.ApplicationWorld, report => {
                const why = WebApps.add(view.url.toString(), view.title, typeof report === "string" ? report : "");
                notify(why !== "" ? Texts.app(why) : qsTr("Adding as an app…"));
            });
        });
    }

    Connections {
        target: WebApps
        function onAdded(name, launcher) {
            root.notify(launcher ? qsTr("%1 is now an app: on the home screen and in Sofa's start page").arg(name)
                                 : qsTr("%1 is now an app in Sofa's start page").arg(name));
        }
        function onFailed(why) {
            root.notify(Texts.app(why));
        }
    }

    // A web app's card on the start page: OK starts it in its own window.
    function launchApp(id) {
        if (!WebApps.launch(id)) {
            notify(qsTr("This app can't be started"));
        }
    }

    function askApp(app) {
        tileMenu.ask(app.title, app.url, [{ text: qsTr("Remove app"), detail: qsTr("Its launcher, sign-ins and site data go too"), value: "remove" }],
            value => withPin(qsTr("Remove a web app"), false, () => {
                const why = WebApps.remove(app.id);
                notify(why !== "" ? Texts.app(why) : qsTr("%1 removed").arg(app.title));
                startPage.refresh();
                startPage.focusFirst();
            }));
    }

    // Ad blocking off or back on for the site in sight, then the page loads again under the new rule, past the cache:
    // a plain reload would show the ads it already has from memory. In private browsing the switch lasts until
    // private browsing ends.
    function toggleAdBlockHere() {
        if (!Session.isWebUrl(currentUrl)) {
            return;
        }
        if (Session.value("adblock") !== "true") {
            notify(qsTr("Ad blocking is turned off in Settings"));
            return;
        }
        const off = !Session.adBlockOffHere(currentUrl);
        // Turning it back on never asks.
        if (off) {
            withPin(qsTr("Turn ad blocking off for this site"), false, () => setAdBlockHere(false));
        } else {
            setAdBlockHere(true);
        }
    }

    function setAdBlockHere(on) {
        const off = !on;
        if (!Session.setAdBlockOffHere(currentUrl, off, privateMode)) {
            return;
        }
        notify(!off ? qsTr("Ad blocking turned on for this site")
               : privateMode ? qsTr("Ad blocking turned off for this site until you leave private browsing")
               : qsTr("Ad blocking turned off for this site"));
        closeMenu();
        if (currentView) {
            currentView.reloadAndBypassCache();
        }
    }

    // `view` was asked to open `url`, which Site filters block (`why`: {site, host, list}): the block screen.
    function siteBlocked(view, url, why) {
        siteBlock.show(view, url, why);
    }

    // Opens the pop-up or redirect blocked last in the tab in sight, once.
    function allowOnce() {
        const target = currentView ? currentView.guard.takePending() : "";
        closeMenu();
        if (target !== "") {
            currentView.guard.userNavigation();
            openInCurrent(target);
        }
    }

    // Settings changed how pages are shown: the pages that are loaded follow at once.
    function readPageLook() {
        pageZoom = Core.pageZoom(Session.value("text_zoom"));
        darkPages = Session.value("dark_pages") === "true";
        for (const id in tabs) {
            if (tabs[id].view) {
                tabs[id].view.zoomFactor = pageZoom;
            }
        }
    }

    function openSettings() {
        withPin(qsTr("Unlock Settings"), true, () => {
            settingsScreen.openPage = !privateMode && Session.isWebUrl(currentUrl) ? currentUrl : "";
            openScreen("settings");
            settingsScreen.start("");
        });
    }

    // --- The parental PIN -----------------------------------------------------------------------------------------

    // Runs `action` once the parental PIN is entered, or at once when none is set. With `stay` (Settings, History)
    // an entered PIN counts for a while, until browsing is back; without it the PIN is asked every time. Leaving
    // the pad puts the focus back where it was, and runs `cancelled` when one is given.
    function withPin(title, stay, action, cancelled) {
        if (!Lock.active || (stay && Lock.isOpen())) {
            action();
            return;
        }
        const focused = root.activeFocusItem;
        pinPad.hidesBehind = false;
        pinPad.ask(title, ok => {
            focusAgain(focused);
            if (ok) {
                if (stay) {
                    Lock.open();
                }
                action();
            } else if (cancelled) {
                cancelled();
            }
        });
    }

    // Gives the focus back to `item`, where it was before the pad. While a dialog closes, the window's own root item
    // holds the focus (a PIN asked from a dialog's answer), and an item no longer on screen can't hold it: then the
    // screen in front takes it, so the remote's keys and Back still reach something.
    function focusAgain(item) {
        if (item && item.visible && item.parent) {
            item.forceActiveFocus();
        } else if (screen === "page" && currentView) {
            if (menuShown) {
                menu.show();
            } else {
                currentView.forceActiveFocus();
            }
        } else {
            focusScreen();
        }
    }

    readonly property bool inSettings: screen === "settings" || screen === "settingsPage" || screen === "setup"
                                     || screen === "dns" || screen === "lists" || screen === "sites"

    // Sofa left the screen: an unlock ends and a pad in sight goes; back in sight with Settings open, the PIN is
    // asked before they show, and leaving the pad goes back to browsing.
    function lockForAbsence(shown) {
        if (!shown) {
            Lock.close();
            pinPad.cancel();
        } else if (Lock.active && inSettings && !pinPad.visible) {
            const focused = root.activeFocusItem;
            pinPad.hidesBehind = true;
            pinPad.ask(qsTr("Unlock Settings"), ok => {
                if (ok) {
                    Lock.open();
                    focusAgain(focused);
                } else {
                    showCurrent();
                }
            });
        }
    }

    // Over a page in full screen a notice shows at the top, where it is seen over a video.
    function notify(text) {
        // Long enough to read from the sofa: longer for more words.
        toast.timeout = Core.noticeMs(text);
        // Said to a screen reader too: a notice never takes the focus.
        speaker.say(text);
        if (videoLayer.active) {
            videoLayer.notice(text);
        } else {
            toast.show(text, "");
        }
    }

    function quit() {
        saveNow();
        Qt.quit();
    }

    // --- Saving the session ---------------------------------------------------------------------------------------

    function scheduleSave() {
        saveTimer.restart();
    }

    function saveNow() {
        saveTimer.stop();
        // A web app's window keeps no session: it always opens on its site.
        if (appMode) {
            return;
        }
        const ids = normalOrder.order();
        const current = normalOrder.current();
        Session.saveTabs(JSON.stringify(ids.map(id => tabs[id] ? tabs[id].url : "")), Math.max(0, ids.indexOf(current)));
        const inSight = (screen === "page") && !privateMode ? currentUrl : "";
        Session.rememberLeftOff(inSight, privateMode);
    }

    Timer {
        id: saveTimer
        interval: 1000
        onTriggered: root.saveNow()
    }

    onClosing: saveNow()

    // --- Start ----------------------------------------------------------------------------------------------------

    // What to show once the first-start question is answered.
    property var afterSetup: null

    Component.onCompleted: {
        if (startFullScreen) {
            root.showFullScreen();
        } else {
            root.show();
        }
        if (appMode) {
            selectTab(addTab(webApp.url, -1));
            showPage();
            return;
        }
        const saved = JSON.parse(Session.savedTabs());
        let inSight = -1;
        saved.addresses.forEach((url, i) => {
            const id = addTab(url, -1);
            tabs[id].quiet = true;
            if (i === saved.current) {
                inSight = id;
            }
        });
        if (inSight < 0) {
            inSight = addTab("", -1);
        }
        selectTab(inSight);

        let show = showStart;
        if (startUrl !== "") {
            // An address from the command line (another app) opens in a tab of its own, unless the tab in sight is
            // empty or no tab fits.
            selectTabForPage();
            currentTab.url = startUrl;
            currentTab.quiet = false;
            show = showPage;
        } else {
            const address = Session.startAddress();
            const choice = Session.value("open_at_start");
            if (choice === "last" && address !== "" && currentUrl !== "") {
                show = showPage;
            } else if (choice === "page" && address !== "") {
                // A tab already on that site is reused, so restarts don't pile up tabs.
                const same = order.order().find(id => Session.sameSite(tabs[id].url, address));
                if (same !== undefined) {
                    selectTab(same);
                } else {
                    selectTabForPage();
                    currentTab.url = address;
                    currentTab.quiet = true;
                }
                show = showPage;
            }
        }
        if (Session.value("search_engine") === "") {
            afterSetup = show;
            screen = "setup";
            setupScreen.start();
        } else {
            show();
            // Not on the first start, which already asks a question. The questions about ad blocking
            // come first, for a copy of Sofa that never asked them.
            Qt.callLater(() => {
                if (!adQuestions.ask()) {
                    tellIfEngineOld();
                }
            });
        }
    }

    // Sofa can't update the web engine, only say once in a while that it is old (Session.takeEngineNotice).
    function tellIfEngineOld() {
        if (!Session.takeEngineNotice()) {
            return;
        }
        const flatpak = Session.isFlatpak();
        engineNotice.ask(qsTr("Sofa's web engine is out of date"),
            (flatpak
                ? qsTr("Sofa shows pages with Qt WebEngine, which comes with its Flatpak runtime. This one is quite old. Sofa can't update it, but updating your apps can.")
                : qsTr("Sofa shows pages with Qt WebEngine, which comes with your system. This one is quite old. Sofa can't update it, but your system's updates can."))
            + " " + qsTr("Older versions may be missing security fixes, and some sites may not work properly. You can keep browsing in the meantime."),
            [{ text: qsTr("Keep browsing"), value: "keep" }, { text: qsTr("How to update"), value: "how" }],
            value => {
                if (value === "how") {
                    Qt.callLater(() => engineNotice.tell(qsTr("How to update"), flatpak
                        ? qsTr("Open Discover and install the updates it lists, or type \"flatpak update\" in a terminal. The web engine comes with the KDE runtime and is updated with it, or with a newer Sofa.")
                        : qsTr("Install your system's updates, in Discover or with your distribution's package manager. If your distribution has no newer Qt WebEngine, Sofa's Flatpak brings a current one.")));
                }
            }, 0);
    }

    KeyboardShortcuts {
        main: root
        onStartSearchRequested: startPage.search()
    }

    // --- What is on screen ----------------------------------------------------------------------------------------

    Item {
        id: pageLayer
        anchors.fill: parent
        visible: root.screen === "page"

        LoadingBar {
            z: 9
            view: root.currentView
        }
        ScrollSign {
            z: 10
            active: pointer.scrollMode
        }

        Pointer {
            id: pointer
            anchors.fill: parent
            z: 10
            target: root.currentView
            host: root.host
            visible: root.pointerOn || videoLayer.pointerMode
            onHold: (x, y) => {
                if (root.currentView) {
                    root.host.mouse(root.currentView, 3, x, y);
                }
            }
        }
        // Watch: the page's main video, playing, in full screen.
        Watch {
            id: watcher
            main: root
        }
        PlayIn {
            id: playIn
            main: root
        }
        // The block screen of Site filters.
        SiteBlock {
            id: siteBlock
            main: root
        }
        // What pages ask to save: both profiles' downloads come here.
        DownloadList {
            id: downloadList
            main: root
        }
        Connections {
            target: root.profile
            function onDownloadRequested(request) {
                downloadList.requested(request);
            }
        }
        Connections {
            target: root.privateProfile
            function onDownloadRequested(request) {
                downloadList.requested(request);
            }
        }


        FindBar {
            id: findBar
            z: 11
            view: root.currentView
            onClosed: if (root.screen === "page" && !root.menuShown && root.currentView) root.currentView.forceActiveFocus()
        }

        // Sofa's controls over a page in full screen.
        VideoLayer {
            id: videoLayer
            anchors.fill: parent
            z: 11
            main: root
            covered: root.dialogOpen || root.menuShown
        }

        BrowseMenu {
            id: menu
            anchors.fill: parent
            z: 12
            visible: root.menuShown
            focus: root.menuShown
            address: root.currentUrl
            privateMode: root.privateMode
            appMode: root.appMode
            canGoBack: root.currentView ? root.currentView.canGoBack : false
            canGoForward: root.currentView ? root.currentView.canGoForward : false
            pointerOn: root.pointerOn
            zoom: root.currentView ? root.currentView.zoomFactor : 1
            loading: root.currentView ? root.currentView.loading : false
            tabs: {
                root.revision;
                const ids = root.order.order();
                const list = ids.map(id => root.tabs[id]).filter(t => t);
                const names = JSON.parse(Session.tabNames(JSON.stringify(list.map(t => t.title)),
                                                          JSON.stringify(list.map(t => t.url)), qsTr("New tab")));
                return list.map((t, i) => ({ id: t.id, name: names[i] || qsTr("New tab"), current: t.id === root.currentId }));
            }
            onAction: name => root.menuAction(name)
            onTabChosen: id => {
                root.selectTab(id);
                root.showCurrent();
            }
            onTabHeld: id => root.askCloseTabs(id)
            onCloseRequested: root.closeMenu()
        }
    }

    Component {
        id: pageComponent

        PageView {}
    }

    // A window opened blank gets its address later: a hidden view takes it (see WindowCatcher).
    Component {
        id: catcherComponent

        WindowCatcher {}
    }

    function catchWindow(view, request, opener, link) {
        const catcher = catcherComponent.createObject(pageLayer, { main: root, profile: view.profile });
        catchers = catchers.concat([catcher]);
        // A tab closed meanwhile is null here.
        catcher.done = target => {
            if (view) {
                view.openWindow(target, opener, link);
            }
        };
        request.openIn(catcher);
    }

    // --- What a page asks ------------------------------------------------------------------------------------------

    function shorten(text) {
        return text.length > 600 ? text.slice(0, 600) + "…" : text;
    }

    // Answers an alert, confirm or prompt the way "no" would, without asking anyone.
    function answerQuietly(request) {
        if (request.type === JavaScriptDialogRequest.DialogTypeAlert) {
            request.dialogAccept("");
        } else {
            request.dialogReject();
        }
    }

    // A page's alert, confirm or prompt, in Sofa's dialog. A page about to be left is let go (the user already chose
    // to leave). A page out of sight, or one that asks more than three times in ten seconds, gets answered without
    // asking: no page can keep the remote busy.
    function askPage(view, request) {
        request.accepted = true;
        const kind = request.type;
        if (kind === JavaScriptDialogRequest.DialogTypeBeforeUnload) {
            request.dialogAccept("");
            return;
        }
        const now = Date.now();
        view.dialogTimes = view.dialogTimes.filter(t => now - t < 10000).concat([now]);
        if (!view.visible || pageAnswer || view.dialogTimes.length > 3) {
            if (view.visible && view.dialogTimes.length === 4) {
                notify(qsTr("This page keeps asking questions: Sofa answers them for it"));
            }
            answerQuietly(request);
            return;
        }
        const origin = Session.label(request.securityOrigin.toString());
        const title = origin !== "" ? qsTr("%1 says").arg(origin) : qsTr("This page says");
        pageAnswerView = view;
        pageAnswer = (ok, text) => {
            if (kind === JavaScriptDialogRequest.DialogTypeAlert || ok) {
                request.dialogAccept(text);
            } else {
                request.dialogReject();
            }
        };
        const message = shorten(request.message);
        if (kind === JavaScriptDialogRequest.DialogTypePrompt) {
            pageText.ask({ title: title, message: message, text: request.defaultText, saveText: qsTr("OK") }, text => {
                answerPage(true, text);
                return "";
            });
        } else if (kind === JavaScriptDialogRequest.DialogTypeConfirm) {
            pageChoice.ask(title, message, [{ text: qsTr("OK"), value: true }, { text: qsTr("Cancel"), value: false }],
                           ok => answerPage(ok, ""), 0);
        } else {
            pageChoice.ask(title, message, [{ text: qsTr("OK"), value: true }], ok => answerPage(true, ""), 0);
        }
    }

    // A page's sign-in (a web address that asks for a user name and password, or a proxy): the name, then the
    // password, each in a dialog. Back at either step cancels the sign-in.
    function askLogin(view, request) {
        request.accepted = true;
        if (!view.visible || pageAnswer) {
            request.dialogReject();
            return;
        }
        const proxy = request.type === AuthenticationDialogRequest.AuthenticationTypeProxy;
        const who = proxy ? request.proxyHost : Session.label(request.url.toString());
        const title = qsTr("Sign in to %1").arg(who);
        const message = shorten(request.realm);
        pageAnswerView = view;
        pageAnswer = ok => {
            if (!ok) {
                request.dialogReject();
            }
        };
        pageText.ask({ title: title, message: message, placeholder: qsTr("User name"), saveText: qsTr("Next") }, user => {
            Qt.callLater(() => pageText.ask({ title: title, message: message, placeholder: qsTr("Password"),
                                              secret: true, saveText: qsTr("Sign in") }, password => {
                pageAnswer = null;
                pageAnswerView = null;
                request.dialogAccept(user, password);
                return "";
            }));
            return "";
        });
    }

    // A page whose certificate can't be trusted. Only the page itself is asked about, and only where going on is
    // possible at all: a frame, a picture or a script with such a certificate is dropped without a word, and so is
    // a page nobody is looking at. "Back to safety" also leaves the page; Back on the remote only says no.
    function askCertificate(view, error) {
        if (!error.isMainFrame || !error.overridable || !view.visible || pageAnswer) {
            error.rejectCertificate();
            return;
        }
        error.defer();
        pageAnswerView = view;
        pageAnswer = ok => {
            if (ok) {
                error.acceptCertificate();
            } else {
                error.rejectCertificate();
            }
        };
        pageChoice.ask(qsTr("Your connection is not private"),
                       qsTr("The security certificate of %1 can't be trusted. Someone may be trying to steal your information.")
                           .arg(Session.label(error.url.toString())),
                       [{ text: qsTr("Back to safety"), value: false }, { text: qsTr("Proceed (unsafe)"), value: true }],
                       proceed => {
            answerPage(proceed, "");
            if (!proceed && view.canGoBack) {
                view.goBack();
            }
        }, 0);
    }

    // The dialog was answered (or cancelled with Back): the page's question gets its answer once.
    function answerPage(ok, text) {
        const answer = pageAnswer;
        if (!answer) {
            return;
        }
        pageAnswer = null;
        pageAnswerView = null;
        answer(ok, text);
    }

    // `view` goes or leaves the screen: a question it asked and nobody answered is answered with "no", and its
    // dialog closes.
    function dropPageRequest(view) {
        if (!pageAnswer || pageAnswerView !== view) {
            return;
        }
        const answer = pageAnswer;
        pageAnswer = null;
        pageAnswerView = null;
        pageChoice.close();
        pageText.close();
        answer(false, "");
    }

    // After a page's dialog: the keys go back to what was under it.
    function pageDialogClosed() {
        Qt.callLater(() => {
            if (pageChoice.visible || pageText.visible) {
                return;
            }
            if (menuShown) {
                menu.show();
            } else if (screen === "page" && currentView) {
                currentView.forceActiveFocus();
            }
        });
    }

    // The link and picture menu (LinkActions) for a press that found `link` and `image` (either may be "").
    function linkMenuOffers(link, image) {
        return linkActions.offers(link, image);
    }

    function askLink(link, text, image) {
        linkActions.ask(link, text, image || "");
    }

    LinkActions {
        id: linkActions
        main: root
        dialog: linkMenu
    }

    StartPage {
        id: startPage
        anchors.fill: parent
        visible: root.screen === "start"
        focus: visible
        privateMode: root.privateMode
        guard: root.withPin
        downloading: downloadList.active
        onBackPressed: root.backOnStart()
        onTyped: text => {
            root.openScreen("search");
            searchScreen.startTyping(text);
        }
        onOpenUrl: url => root.openInCurrent(url)
        onSearch: {
            root.openScreen("search");
            searchScreen.start("");
        }
        onOpenBookmarks: folder => {
            root.openScreen("bookmarks");
            bookmarksScreen.start(folder);
        }
        onOpenHistory: {
            root.openScreen("history");
            historyScreen.start();
        }
        onTogglePrivate: root.togglePrivate()
        onSay: words => root.notify(words)
        onOpenDownloads: root.openDownloads()
        onOpenSettings: root.openSettings()
        onExitRequested: root.quit()
        onTileHeld: tile => tileMenu.ask(tile.title, tile.url, [
            { text: qsTr("Move"), detail: qsTr("Then Left and Right, and OK to put it down"), value: "move" },
            { text: qsTr("Edit"), value: "edit" },
            { text: qsTr("Remove"), value: "remove" }
        ], value => {
            if (value === "move") {
                startPage.startMoving(tile.id);
            } else if (value === "edit") {
                root.editTile(tile);
            } else {
                Library.removeTile(tile.id);
                startPage.refresh();
                startPage.focusFirst();
            }
        })
        onLaunchApp: id => root.launchApp(id)
        onAppHeld: app => root.askApp(app)
        onAddTile: root.editTile(null)
    }

    // Adds a Quick access tile (`tile` null) or changes one: its address, then its name.
    function editTile(tile) {
        tileDialog.ask({ title: tile ? qsTr("Site address") : qsTr("Add site"), text: tile ? tile.url : "https://", address: true,
                         message: qsTr("The page this tile opens.") }, typed => {
            const url = Session.webAddress(typed);
            if (url === "") {
                return qsTr("Type a web address, such as example.com.");
            }
            Qt.callLater(() => tileDialog.ask({ title: qsTr("Tile name"), text: tile ? tile.title : Session.label(url) }, name => {
                if (tile) {
                    Library.updateTile(tile.id, name, url);
                } else {
                    Library.addTile(name, url);
                }
                startPage.refresh();
                startPage.focusFirst();
                return "";
            }));
            return "";
        });
    }

    SearchScreen {
        id: searchScreen
        anchors.fill: parent
        visible: root.screen === "search"
        focus: visible
        onOpenText: text => root.openInCurrent(Session.resolveAddress(text))
        onOpenUrl: url => root.openInCurrent(url)
        onBack: root.screenBack()
    }

    BookmarksScreen {
        id: bookmarksScreen
        anchors.fill: parent
        visible: root.screen === "bookmarks"
        focus: visible
        guard: root.withPin
        onOpenUrl: url => root.openInCurrent(url)
        onSay: words => root.notify(words)
        onBack: root.screenBack()
    }

    HistoryScreen {
        id: historyScreen
        anchors.fill: parent
        visible: root.screen === "history"
        focus: visible
        guard: root.withPin
        onOpenUrl: url => root.openInCurrent(url)
        onBack: root.screenBack()
    }

    DownloadsScreen {
        id: downloadsScreen
        anchors.fill: parent
        visible: root.screen === "downloads"
        focus: visible
        downloads: downloadList
        onNotice: text => root.notify(text)
        onBack: root.screenBack()
    }

    SettingsScreen {
        id: settingsScreen
        anchors.fill: parent
        visible: root.screen === "settings"
        focus: visible
        pinPad: pinPad
        onPageLookChanged: root.readPageLook()
        onClearRequested: root.clearBrowsingData()
        onRestored: root.pointerRevision++
        onNotify: text => root.notify(text)
        onChooseEngine: {
            root.openScreen("setup");
            setupScreen.start();
        }
        onOpenDns: {
            root.openScreen("dns");
            dnsScreen.start();
        }
        onPageRequested: name => {
            root.openScreen("settingsPage");
            settingsPages.show(name);
        }
        onOpenLists: {
            root.openScreen("lists");
            listsScreen.start();
        }
        onOpenSites: {
            root.openScreen("sites");
            sitesScreen.start();
        }
        onSay: words => root.notify(words)
        onBack: root.screenBack()
    }

    DnsScreen {
        id: dnsScreen
        anchors.fill: parent
        visible: root.screen === "dns"
        focus: visible
        client: root.doh
        windowShown: root.host.windowShown
        onNotice: text => root.notify(text)
        onBack: root.screenBack()
    }

    // The pages Settings opens over itself.
    SettingsPages {
        id: settingsPages
        anchors.fill: parent
        visible: root.screen === "settingsPage"
        focus: visible
        menuButtons: menu.slots()
        startThings: startPage.slots()
        onBack: root.screenBack()
        onNotify: text => root.notify(text)
    }

    FilterListsScreen {
        id: listsScreen
        anchors.fill: parent
        visible: root.screen === "lists"
        focus: visible
        onSay: words => root.notify(words)
        onBack: root.screenBack()
    }

    SiteFiltersScreen {
        id: sitesScreen
        anchors.fill: parent
        visible: root.screen === "sites"
        focus: visible
        onSay: words => root.notify(words)
        onBack: root.screenBack()
    }

    FilterListWatch {
        windowShown: root.host.windowShown
        onSay: words => root.notify(words)
        // Whether the lists hide anything on pages may have changed: documents opened from now on follow.
        onCompiled: root.host.setPageScript(Session.pageScript())
    }

    SetupScreen {
        id: setupScreen
        anchors.fill: parent
        visible: root.screen === "setup"
        focus: visible
        onDone: {
            if (root.afterSetup) {
                const next = root.afterSetup;
                root.afterSetup = null;
                next();
                Qt.callLater(adQuestions.ask);
            } else {
                root.screenBack();
            }
        }
    }

    // The questions about ad blocking asked once (stronger blocking, list updates).
    AdQuestions {
        id: adQuestions
        onSay: words => root.notify(words)
        onDone: {
            if (root.screen === "page" && root.currentView) {
                root.currentView.forceActiveFocus();
            } else {
                root.focusScreen();
            }
        }
    }

    ChoiceDialog {
        id: engineNotice
        onClosed: Qt.callLater(() => {
            if (engineNotice.visible) {
                return;
            }
            if (root.screen === "page" && root.currentView) {
                root.currentView.forceActiveFocus();
            } else if (root.screen === "start") {
                startPage.focusFirst();
            }
        })
    }
    // The dialogs a page asks for (askPage, askLogin).
    ChoiceDialog {
        id: pageChoice
        onCancelled: root.answerPage(false, "")
        onClosed: root.pageDialogClosed()
    }
    TextDialog {
        id: pageText
        onCancelled: root.answerPage(false, "")
        onClosed: root.pageDialogClosed()
    }
    ChoiceDialog {
        id: linkMenu
        onClosed: if (root.screen === "page" && root.currentView) root.currentView.forceActiveFocus()
    }
    ChoiceDialog {
        id: tabMenu
        onClosed: if (root.menuShown) menu.show()
    }
    ChoiceDialog {
        id: tileMenu
        onClosed: if (root.screen === "start" && !tileDialog.visible && startPage.movingTile < 0) startPage.focusFirst()
    }
    TextDialog {
        id: tileDialog
        onClosed: if (root.screen === "start" && !tileMenu.visible) startPage.focusFirst()
    }

    // The parental PIN, asked over everything.
    PinPad {
        id: pinPad
        anchors.fill: parent
    }

    // Says a notice to a screen reader (an announcement: it is read without moving the focus).
    Item {
        id: speaker
        function say(text) {
            Accessible.announce(text);
        }
    }

    // Short notices ("Bookmarked", "Pop-up blocked"), over everything but the dialogs.
    BigscreenUI.Toast {
        id: toast
        z: 100
        timeout: 4000
        // Over the menu's panel when it is open, so it never covers a button.
        anchors.bottomMargin: root.menuShown ? menu.panelHeight + Kirigami.Units.gridUnit
                                             : BigscreenUI.Units.verticalScreenMarginFor(root.height)
    }
}
