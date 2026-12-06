// SPDX-License-Identifier: GPL-3.0-only
//
// A window opened blank (window.open("") and an address set later): a hidden view in the opener's profile takes it,
// hands its first address to the opener's tab for the pop-up rules, and goes. It never loads anything; a window that
// gets no address in 10 seconds (filled by the page's script instead) is dropped. `main` is the browser window.

import QtQuick
import QtWebEngine

WebEngineView {
    id: catcher

    // The browser window this catcher belongs to; it keeps the list of live catchers.
    required property var main
    property var done: null

    visible: false
    width: 1
    height: 1
    audioMuted: true
    settings.webRTCPublicInterfacesOnly: true
    settings.localContentCanAccessFileUrls: false
    settings.unknownUrlSchemePolicy: WebEngineSettings.DisallowUnknownUrlSchemes
    settings.javascriptEnabled: Switches.javascript
    Component.onDestruction: main.catchers = main.catchers.filter(c => c !== catcher)
    onNavigationRequested: request => {
        request.reject();
        if (request.isMainFrame && done) {
            const handOver = done;
            done = null;
            handOver(request.url.toString());
            Qt.callLater(catcher.destroy);
        }
    }
    onPermissionRequested: permission => permission.deny()
    onDesktopMediaRequested: request => request.cancel()
    onRegisterProtocolHandlerRequested: request => request.reject()
    onFileSystemAccessRequested: request => request.reject()
    onSelectClientCertificate: selection => selection.selectNone()
    onWebAuthUxRequested: request => request.cancel()
    onNewWindowRequested: request => {}
    // It never shows anything, so nothing is asked either.
    onJavaScriptDialogRequested: request => {
        request.accepted = true;
        request.dialogReject();
    }
    onAuthenticationDialogRequested: request => {
        request.accepted = true;
        request.dialogReject();
    }
    onFileDialogRequested: request => {
        request.accepted = true;
        request.dialogReject();
    }
    onColorDialogRequested: request => {
        request.accepted = true;
        request.dialogReject();
    }

    Timer {
        interval: 10000
        running: true
        onTriggered: catcher.destroy()
    }
}
