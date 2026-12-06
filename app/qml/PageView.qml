// SPDX-License-Identifier: GPL-3.0-only
//
// One tab's page: a web engine view with Sofa's rules around it (quiet while out of sight, the pop-up and redirect
// rules, dialogs in Sofa's own dialogs, history, full screen). `main` is the browser window it lives in.

import QtQuick
import QtWebEngine
import Sofa

WebEngineView {
    id: view

    // The browser window this page lives in (what it shows, its tabs, its dialogs).
    required property var main
    property int tabId: -1
    // The page process ended while out of sight: reload when shown.
    property bool stopped: false
    // When the page process ended lately while the page was in sight (milliseconds since 1970).
    property var crashTimes: []
    // History counts the visits the user made: the next load is Sofa's own (a tab brought back at start, an
    // unloaded tab shown again, a reload after a crash) and doesn't count.
    property bool quietLoad: false
    // Whether the load under way counts as a visit; a reload doesn't.
    property bool countsAsVisit: true
    readonly property var tab: (main.revision, main.tabs[tabId] || null)
    // What ad blocking stopped since the page in this tab started: requests, pop-ups and redirects.
    property int blocked: 0
    // A page is loading; until its address shows, the page before may still be the one in the tab.
    property bool freshPage: false

    // Adds the requests blocked on this page's site since the last look, and gives the page's count.
    function countBlocked() {
        blocked += FilterLists.takeBlocked(url.toString());
        return blocked;
    }

    // Requests are counted by site and a page starts at zero. What the page before had blocked while the new one
    // was on its way is dropped when the new one takes its place; an address a page changes by itself keeps its
    // count.
    function pageTookOver() {
        if (freshPage) {
            freshPage = false;
            FilterLists.takeBlocked(url.toString());
            blocked = 0;
        }
    }

    // Running again; an unloaded page loads anew, which isn't a visit.
    function wake() {
        if (lifecycleState === WebEngineView.LifecycleState.Discarded) {
            quietLoad = true;
        }
        if (lifecycleState !== WebEngineView.LifecycleState.Active) {
            lifecycleState = WebEngineView.LifecycleState.Active;
        }
    }

    function reloadQuietly() {
        quietLoad = true;
        reload();
    }

    // Runs `script` in the page's frames, every one of them, where the page's own scripts can't interfere.
    function runInFrames(script) {
        const frames = [mainFrame];
        while (frames.length > 0) {
            const frame = frames.pop();
            frame.runJavaScript(script, WebEngineScript.ApplicationWorld, () => {});
            frames.push(...frame.children);
        }
    }

    // Takes the focus out of the page's text field (in whichever frame it is), so the on-screen keyboard
    // hides and the remote's keys mean the pointer again. A frame that holds the focus is let go from the
    // page around it; an editable page or frame (a rich text editor) is let go of itself.
    function leaveField() {
        runInFrames("{ const e = document.activeElement; if (e && (e.tagName === 'IFRAME' || e.isContentEditable"
                    + " || /^(INPUT|TEXTAREA|SELECT)$/.test(e.tagName))) e.blur(); }");
    }

    // Stops what the page plays: every <video> and <audio> in every frame, so it stays paused when the page
    // comes back (the user starts it again).
    function pauseMedia() {
        runInFrames("for (const m of document.querySelectorAll('video, audio')) { if (!m.paused) m.pause(); }");
    }

    anchors.fill: parent
    // In sight: Sofa shows this tab, and Sofa's window itself can be seen.
    visible: main.screen === "page" && main.currentId === tabId && main.host.windowShown
    activeFocusOnPress: true
    settings.focusOnNavigationEnabled: false
    // A page sees only the network address the internet sees (no local one through WebRTC), and a local
    // file can't read other files.
    settings.webRTCPublicInterfacesOnly: true
    settings.localContentCanAccessFileUrls: false
    // Addresses only another program could open: the engine asks onNavigationRequested about each (it would drop
    // them unasked otherwise, and the page's own web address for such a link would be lost), and every one is
    // refused there. Nothing is ever handed to another program.
    settings.unknownUrlSchemePolicy: WebEngineSettings.AllowAllUnknownUrlSchemes
    // Settings' page switches: whether pages run scripts, and whether video and sound start without a press.
    settings.javascriptEnabled: Switches.javascript
    settings.playbackRequiresUserGesture: !Switches.autoplay
    // Global Privacy Control as a page's own scripts read it (the request header is added for every request).
    readonly property bool tellsGpc: Switches.gpc
    onTellsGpcChanged: putGpcScript()
    Component.onCompleted: putGpcScript()
    function putGpcScript() {
        for (const old of userScripts.find("sofa-gpc")) {
            userScripts.remove(old);
        }
        if (!tellsGpc) {
            return;
        }
        const script = WebEngine.script();
        script.name = "sofa-gpc";
        script.sourceCode = Switches.gpcScript;
        script.injectionPoint = WebEngineScript.DocumentCreation;
        script.worldId = WebEngineScript.MainWorld;
        script.runsOnSubFrames = true;
        userScripts.insert(script);
    }
    // Sites without a dark theme of their own are darkened when Settings say so.
    settings.forceDarkMode: main.darkPages

    // Out of sight (another tab or screen in front, or Sofa's window hidden): muted at once, then its media
    // paused and the page frozen, so it can't play, run or open anything. In sight: running again, its media
    // still paused. The steps wait a little so a window hidden for a blink doesn't stop a video.
    onVisibleChanged: {
        // A question this page asked goes unanswered no longer than the page is in sight. (While the view is being
        // made, this can run before `main` is given.)
        if (!visible && main) {
            main.dropPageRequest(view);
        }
        if (visible) {
            quietSteps.stop();
            audioMuted = false;
            wake();
            if (stopped) {
                stopped = false;
                reloadQuietly();
            }
        } else {
            audioMuted = true;
            quietSteps.step = 0;
            quietSteps.restart();
        }
    }

    Timer {
        id: quietSteps

        property int step: 0

        interval: 400
        repeat: true
        onTriggered: {
            if (view.visible || view.lifecycleState !== WebEngineView.LifecycleState.Active) {
                stop();
            } else if (step++ === 0) {
                // The pause runs before the freeze, which would hold it back.
                view.pauseMedia();
            } else {
                stop();
                view.lifecycleState = WebEngineView.LifecycleState.Frozen;
            }
        }
    }

    onUrlChanged: {
        pageTookOver();
        const t = main.tabs[tabId];
        if (t && url.toString() !== "" && url.toString() !== t.url) {
            t.url = url.toString();
            main.revision++;
            main.scheduleSave();
        }
    }

    // The address of the page that failed to load, while its error page shows: that page keeps its address as its
    // name (the error page's title names no page), and History keeps the name it had.
    property string failedUrl: ""

    onTitleChanged: {
        const t = main.tabs[tabId];
        if (!t) {
            return;
        }
        const failed = failedUrl !== "" && url.toString() === failedUrl;
        t.title = failed ? "" : title;
        main.revision++;
        if (!t.private && !failed && !main.appMode) {
            Library.updateTitle(url.toString(), title);
        }
    }

    // The pop-up and redirect rules of this tab: what the user pressed explains where the page may go.
    property PopupGuard guard: PopupGuard {
        // A link laid over the page to open an ad on the first press is gone; the next press reaches the page.
        onTrapRemoved: {
            if (view.visible) {
                view.main.notify(qsTr("Blocked a pop-up. To open it, use Allow once in the menu."));
            }
        }
    }
    // Between a load's start and its end (the engine's own "loading" turns on earlier, for any navigation).
    property bool inLoad: false
    // The last load failed because the page's name could not be looked up.
    property bool nameFailed: false
    Connections {
        target: Dns
        function onSystemTookOver() {
            if (view.nameFailed && view.visible) {
                view.reload();
            }
        }
    }

    // Opens a window's first address in this tab, unless the pop-up rules block it. Only web pages open.
    function openWindow(target, opener, link) {
        if (!visible || !Session.isWebUrl(target)) {
            return;
        }
        if (guard.window(target, opener, link)) {
            // A web app's window keeps to its site: a window to another one opens in the browser.
            if (!WebApps.inScope(target)) {
                WebApps.openInBrowser(target);
                main.notify(qsTr("Opened in Sofa"));
                return;
            }
            // The window came from a press, so its redirects are the user's too.
            guard.userNavigation();
            url = target;
        } else {
            guard.blocked(target);
            blocked++;
            main.notify(qsTr("Blocked a pop-up. To open it, use Allow once in the menu."));
        }
    }

    // The profile's page scripts (Host) say here what each press landed on, and what the page's videos do.
    // So does its hiding script, asking what the filter lists hide in its document; the answer goes to every frame
    // and the one that asked takes it.
    onJavaScriptConsoleMessage: (level, message, lineNumber, sourceId) => {
        if (guard.report(message) || video.report(message)) {
            return;
        }
        const answer = FilterLists.hidingAnswer(message, url.toString());
        if (answer !== "") {
            runInFrames(answer);
        }
    }

    // Sofa's video controls for this tab: what the page's video script reports, and the rules of the keys while the
    // page is in full screen.
    property VideoControl video: VideoControl {
        onCommand: (cmd, value, hasValue) => view.videoCommand(cmd, hasValue ? value : NaN, "")
        onExitWanted: view.main.leaveFullScreen(view)
        onWatchWanted: view.main.watch()
    }

    // Gives the page's video script the command `cmd` ("toggle", "seekBy", "watch" …) with its number (NaN: none),
    // for the frame named `frameName` when one is meant. It starts at the top frame; each frame answers whether its
    // video took the command or the frames inside it should be asked.
    function videoCommand(cmd, value, frameName) {
        const ask = (frame, under) => {
            const script = video.call(cmd, value, frameName, under);
            if (script === "") {
                return;
            }
            frame.runJavaScript(script, WebEngineScript.ApplicationWorld, answer => {
                const next = typeof answer === "string" ? answer : "";
                if (video.taken(next)) {
                    return;
                }
                for (const child of frame.children) {
                    ask(child, next);
                }
            });
        };
        ask(mainFrame, "");
    }

    // In full screen Sofa's controls drive the page's video; a moment later, so the page has settled in.
    onIsFullScreenChanged: {
        if (isFullScreen) {
            video.enter();
            watchTimer.restart();
        } else {
            watchTimer.stop();
            video.exit();
        }
    }

    Timer {
        id: watchTimer
        interval: 300
        onTriggered: view.videoCommand("watch", NaN, "")
    }

    onNavigationRequested: request => {
        // Pages never start other apps: an address only another program could open (mailto:, tel:, an app's own
        // kind) is refused here, in the page or in a frame, pressed or not. An app link that names a web page to
        // use instead goes there.
        const instead = OtherApps.instead(request.url.toString());
        if (instead !== "") {
            request.reject();
            if (instead !== "-" && request.isMainFrame) {
                Qt.callLater(() => { view.url = instead; });
            } else if (visible && request.isMainFrame) {
                main.notify(qsTr("Sofa doesn't open other apps from web pages"));
            }
            return;
        }
        if (!request.isMainFrame) {
            return;
        }
        // Site filters: a blocked site opens nowhere, whichever way it was asked for (typed, a link, a redirect,
        // Back); the page before stays, and the block screen says why.
        const siteBlocked = SiteFilters.listed(request.url.toString());
        if (siteBlocked !== "") {
            request.reject();
            if (visible) {
                main.siteBlocked(view, request.url.toString(), JSON.parse(siteBlocked));
            }
            return;
        }
        // A page on the home network is looked up by this computer's DNS: no DNS service outside knows its name.
        Dns.opening(request.url.toString());
        const type = request.navigationType;
        // The engine calls a meta refresh and location.replace() redirects too; those come once the page has
        // loaded, while a server's redirect comes during its navigation's load. Only that one is a hop.
        const redirect = type === WebEngineNavigationRequest.RedirectNavigation && inLoad;
        if (type === WebEngineNavigationRequest.TypedNavigation
                || type === WebEngineNavigationRequest.BackForwardNavigation
                || type === WebEngineNavigationRequest.ReloadNavigation) {
            // Sofa's own loads, Back and Reload: not the page's doing.
            guard.userNavigation();
        } else {
            // Qt 6.12 says whether a press started it; before that, a recent press counts.
            const gesture = request.userInitiated === undefined ? -1 : request.userInitiated ? 1 : 0;
            const target = request.url.toString();
            if (!guard.navigation(target, url.toString(), gesture, redirect)) {
                request.reject();
                guard.blocked(target);
                blocked++;
                main.notify(qsTr("Blocked a redirect. To follow it, use Allow once in the menu."));
                return;
            }
        }
        // A web app's window keeps to its site: a link pressed to another site opens in the browser.
        if (type === WebEngineNavigationRequest.LinkClickedNavigation && !WebApps.inScope(request.url.toString())) {
            request.reject();
            WebApps.openInBrowser(request.url.toString());
            main.notify(qsTr("Opened in Sofa"));
            return;
        }
        // A redirect keeps what the navigation it belongs to decided.
        if (redirect) {
            return;
        }
        countsAsVisit = !quietLoad && type !== WebEngineNavigationRequest.ReloadNavigation;
        quietLoad = false;
    }

    onLoadingChanged: loadingInfo => {
        if (loadingInfo.status === WebEngineLoadingInfo.LoadStartedStatus) {
            guard.pageStarted();
            // Now and then, a check that the DNS services chosen in Settings still answer.
            Dns.pageStarted();
            FilterLists.takeBlocked(url.toString());
            blocked = 0;
            video.pageStarted();
        }
        // A name that could not be looked up: perhaps the chosen DNS services are gone. If they are, this
        // computer's DNS takes over (unless Settings says never) and the page is asked for once more.
        nameFailed = loadingInfo.status === WebEngineLoadingInfo.LoadFailedStatus
                     && loadingInfo.errorDomain === WebEngineLoadingInfo.DnsErrorDomain;
        if (nameFailed) {
            Dns.lookupFailed();
        }
        if (loadingInfo.status === WebEngineLoadingInfo.LoadStartedStatus) {
            failedUrl = "";
        } else if (loadingInfo.status === WebEngineLoadingInfo.LoadFailedStatus
                   && loadingInfo.errorDomain !== WebEngineLoadingInfo.NoErrorDomain && loadingInfo.errorCode !== -3) {
            // (-3: given up, as for a link that turned into a download: the page in sight stays.)
            failedUrl = loadingInfo.url.toString();
            const t = main.tabs[tabId];
            if (t && t.title !== "" && url.toString() === failedUrl) {
                t.title = "";
                main.revision++;
            }
        }
        freshPage = loadingInfo.status === WebEngineLoadingInfo.LoadStartedStatus;
        inLoad = loadingInfo.status === WebEngineLoadingInfo.LoadStartedStatus;
        // A load the engine starts without asking (an unloaded page coming back) still meets Sofa's mark.
        if (loadingInfo.status === WebEngineLoadingInfo.LoadStartedStatus && quietLoad) {
            countsAsVisit = false;
            quietLoad = false;
        }
        const t = main.tabs[tabId];
        if (t && !t.private && !main.appMode && countsAsVisit && loadingInfo.status === WebEngineLoadingInfo.LoadSucceededStatus) {
            Library.recordVisit(title, loadingInfo.url.toString());
        }
    }

    // Private by default: pages get no camera, microphone, location, screen or notifications, and are not asked
    // twice. Nothing is asked of the user and nothing is remembered (the profile keeps no answers).
    onPermissionRequested: permission => permission.deny()
    // The other things a page can ask a browser for are refused the same way: sharing the screen or a window,
    // becoming the program that opens a kind of link, reading and writing the computer's files, a certificate that
    // says who the user is, and a security key.
    onDesktopMediaRequested: request => request.cancel()
    onRegisterProtocolHandlerRequested: request => request.reject()
    onFileSystemAccessRequested: request => request.reject()
    onSelectClientCertificate: selection => selection.selectNone()
    onWebAuthUxRequested: request => request.cancel()

    // A certificate that can't be trusted: asked on the page itself, never passed in silence.
    onCertificateError: error => main.askCertificate(view, error)

    // What a page asks with a dialog (alert, confirm, prompt, sign in) is asked in Sofa's own dialogs, which
    // the remote can answer; the engine's own would stay unseen and unreachable. Choosing a file or a colour
    // is not offered yet.
    property var dialogTimes: []
    onJavaScriptDialogRequested: request => main.askPage(view, request)
    onAuthenticationDialogRequested: request => main.askLogin(view, request)
    onFileDialogRequested: request => {
        request.accepted = true;
        request.dialogReject();
        if (visible) {
            main.notify(qsTr("Choosing a file is not possible in Sofa yet"));
        }
    }
    onColorDialogRequested: request => {
        request.accepted = true;
        request.dialogReject();
    }

    // A window the page opens on a press (a link with target=_blank, window.open on a click) opens in this
    // tab if the pop-up rules allow it; windows a page opens on its own are dropped. Only the user opens tabs.
    // A window opened blank gets its address later: a hidden view catches the first one.
    onNewWindowRequested: request => {
        if (!guard.windowRequested(request.userInitiated)) {
            main.notify(qsTr("Pop-up blocked"));
            return;
        }
        // What the press was on now, before the page can move things.
        const link = guard.link();
        const opener = url.toString();
        const first = request.requestedUrl.toString();
        if (first === "" || first === "about:blank") {
            main.catchWindow(view, request, opener, link);
        } else {
            openWindow(first, opener, link);
        }
    }

    // A link or picture held with OK (or right-clicked): Sofa's link and picture menu instead of the engine's.
    onContextMenuRequested: request => {
        request.accepted = true;
        const link = request.linkUrl.toString();
        const image = request.mediaType === ContextMenuRequest.MediaTypeImage ? request.mediaUrl.toString() : "";
        const found = main.linkMenuOffers(link, image);
        main.pointerView.answered(found);
        if (found) {
            main.askLink(link, request.linkText, image);
        }
    }

    // Leaving the page's full screen gives the window back the mode it had before (F11 may have changed it).
    onFullScreenRequested: request => {
        request.accept();
        if (request.toggleOn) {
            if (main.visibility !== Window.FullScreen) {
                main.windowedBeforePage = true;
            }
            main.showFullScreen();
        } else if (main.windowedBeforePage) {
            main.windowedBeforePage = false;
            main.showNormal();
        }
    }

    // The engine's page process ended (out of memory, a crash): the tab reloads now if in sight, or else
    // when shown again.
    onRenderProcessTerminated: (status, code) => {
        video.pageStarted();
        if (status === WebEngineView.NormalTerminationStatus) {
            return;
        }
        if (visible) {
            // A page that stops again and again is left alone after two tries in half a minute.
            const now = Date.now();
            crashTimes = crashTimes.filter(t => now - t < 30000).concat([now]);
            if (crashTimes.length > 2) {
                main.notify(qsTr("This page keeps stopping. Open it again from the menu to try once more."));
                stopped = true;
                crashTimes = [];
            } else {
                main.notify(qsTr("This page stopped. Reloading it."));
                reloadQuietly();
            }
        } else {
            stopped = true;
        }
    }
}
