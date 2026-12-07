// SPDX-License-Identifier: GPL-3.0-only
//
// The downloads: every file a page hands over is asked about first ("Download file?"), then saved into the user's
// Downloads folder under a name no file there has. A page that isn't the one in front can't start a download. The
// list is what the Downloads screen shows; finished and failed downloads are kept between runs, except those of
// private browsing, which leave the list when it ends (the files stay).

import QtQuick
import QtWebEngine
import Sofa
import "texts.js" as Texts

Item {
    id: list

    // The browser window.
    required property var main
    // The downloads, newest first:
    // {name, folder, url, mime, total, received, speed, state, error, request, isPrivate}.
    // `state`: "running", "paused", "failed" or "done". `request` is the engine's download while Sofa runs, null for
    // one kept from an earlier run. `total` is 0 when the size isn't known.
    property var items: []
    // Counts every change inside an item (progress, state); `items` itself changes when one comes or goes.
    property int revision: 0
    // Something is downloading.
    readonly property bool active: (revision, items.some(i => i.state === "running"))
    // The question "Download file?" is on screen.
    readonly property bool asking: question.visible

    Component.onCompleted: {
        items = JSON.parse(DownloadFiles.list()).map(r => ({
            name: r.name, folder: r.folder, url: r.url, mime: r.mime, total: r.failed ? 0 : r.bytes, received: r.bytes,
            speed: 0, state: r.failed ? "failed" : "done", error: r.error, request: null, isPrivate: false
        }));
    }

    // A page asked to save a file (the engine's download request). Unless it is taken here, the engine drops it.
    function requested(request) {
        const inFront = main.screen === "page" && request.view !== null && request.view === main.currentView;
        if (!inFront || asking) {
            return;
        }
        // Nothing is downloaded from a site Site filters block (the engine stops the request itself as well).
        const siteBlocked = SiteFilters.listed(request.url.toString());
        if (siteBlocked !== "") {
            const why = JSON.parse(siteBlocked);
            request.cancel();
            main.notify(qsTr("%1 is on the %2 list in Site filters, so Sofa doesn't download from it.").arg(why.site).arg(Texts.siteList(why.category, why.list)));
            return;
        }
        const folder = DownloadFiles.folder();
        if (folder === "") {
            main.notify(qsTr("Download failed: %1").arg(qsTr("there is no Downloads folder")));
            return;
        }
        const reserved = items.filter(i => i.state === "running" || i.state === "paused").map(i => i.name).join("\n");
        const name = DownloadFiles.freeName(folder, request.downloadFileName, reserved);
        const url = request.url.toString();
        const isPrivate = request.view.profile.offTheRecord;
        // The engine wants its answer now, and the user hasn't given one yet: the download is taken and held at
        // once, and goes on or is dropped with the answer.
        request.downloadDirectory = folder;
        request.downloadFileName = name;
        request.accept();
        request.pause();
        const size = request.totalBytes > 0 ? " (" + DownloadFiles.sizeText(request.totalBytes) + ")" : "";
        // A file made by the page itself has no site of its own: the page's is named.
        const host = DownloadFiles.host(url) || DownloadFiles.host(request.view.url.toString());
        question.request = request;
        question.ask(qsTr("Download file?"), qsTr("%1\nfrom %2").arg(name + size).arg(host), [
            { text: qsTr("Download"), value: true },
            { text: qsTr("Cancel"), value: false }
        ], yes => {
            question.request = null;
            if (yes) {
                start(request, name, folder, url, isPrivate);
            } else {
                drop(request);
            }
        }, 0);
    }

    // The answer was no: the download stops, and what arrived meanwhile goes (a small file can be whole before the
    // question is read; its name was free, so nothing else is deleted).
    function drop(request) {
        const folder = request.downloadDirectory;
        const name = request.downloadFileName;
        request.cancel();
        DownloadFiles.deleteFile(folder, name);
    }

    function start(request, name, folder, url, isPrivate) {
        const item = {
            name: name, folder: folder, url: url, mime: request.mimeType, total: Math.max(0, request.totalBytes),
            received: Math.max(0, request.receivedBytes), speed: 0, state: "running", error: "", request: request,
            isPrivate: isPrivate, lastReceived: Math.max(0, request.receivedBytes)
        };
        request.stateChanged.connect(() => follow(item));
        request.isPausedChanged.connect(() => follow(item));
        request.receivedBytesChanged.connect(() => follow(item));
        request.totalBytesChanged.connect(() => follow(item));
        items = [item].concat(items);
        request.resume();
        main.notify(qsTr("Downloading %1").arg(name));
        follow(item);
    }

    // Reads an item's state from the engine's download.
    function follow(item) {
        const request = item.request;
        if (!request || items.indexOf(item) < 0) {
            return;
        }
        const was = item.state;
        item.received = Math.max(0, request.receivedBytes);
        item.total = Math.max(0, request.totalBytes);
        switch (request.state) {
        case WebEngineDownloadRequest.DownloadCompleted:
            item.state = "done";
            item.total = item.received;
            break;
        case WebEngineDownloadRequest.DownloadInterrupted:
            item.state = "failed";
            item.error = request.interruptReasonString;
            break;
        case WebEngineDownloadRequest.DownloadCancelled:
            forget(item);
            return;
        default:
            item.state = request.isPaused ? "paused" : "running";
        }
        if (item.state !== "running") {
            item.speed = 0;
        }
        revision++;
        if (item.state !== was) {
            if (item.state === "done") {
                main.notify(qsTr("Downloaded %1").arg(item.name));
            } else if (item.state === "failed" && !item.failureSaid) {
                // Said once: the engine may try again by itself and fail again.
                item.failureSaid = true;
                main.notify(qsTr("Download failed: %1").arg(item.error));
            }
            keep();
        }
    }

    // OK on a download: pause or go on; a failed one tries again where it stopped.
    function pause(item) {
        if (item.request && item.state === "running") {
            item.request.pause();
        }
    }

    function resume(item) {
        if (item.request && (item.state === "paused" || item.state === "failed")) {
            item.failureSaid = false;
            item.request.resume();
        }
    }

    // Whether a failed download can be tried again: only while the engine still holds it.
    function canRetry(item) {
        return item.state === "failed" && item.request !== null;
    }

    // Stops a download and deletes what arrived, or deletes a finished download's file. False when the file
    // could not be deleted (the download then stays listed).
    function remove(item) {
        if (item.state === "done") {
            if (!DownloadFiles.deleteFile(item.folder, item.name)) {
                return false;
            }
            forget(item);
        } else if (item.request) {
            // The engine deletes the part that arrived; the item leaves the list when it says "cancelled".
            item.request.cancel();
            forget(item);
        } else {
            forget(item);
        }
        return true;
    }

    // Takes a download off the list; a finished one's file stays.
    function forget(item) {
        if (items.indexOf(item) < 0) {
            return;
        }
        items = items.filter(i => i !== item);
        keep();
    }

    function clearFinished() {
        items = items.filter(i => i.state !== "done");
        keep();
    }

    // Private browsing ended: its downloads leave the list, and those still on their way stop with it.
    function forgetPrivate() {
        const gone = items.filter(i => i.isPrivate);
        if (gone.length === 0) {
            return;
        }
        items = items.filter(i => !i.isPrivate);
        for (const item of gone) {
            if (item.request && item.state !== "done") {
                item.request.cancel();
            }
        }
        keep();
    }

    // Writes the downloads that are over, for the next run.
    function keep() {
        DownloadFiles.keepList(JSON.stringify(items.filter(i => !i.isPrivate && (i.state === "done" || i.state === "failed")).map(i => ({
            name: i.name, folder: i.folder, url: i.url, mime: i.mime, bytes: i.received, failed: i.state === "failed", error: i.error
        }))));
    }

    // How fast each download goes, once a second.
    Timer {
        interval: 1000
        repeat: true
        running: list.active
        onTriggered: {
            for (const item of list.items) {
                if (item.state === "running") {
                    const now = item.received - (item.lastReceived || 0);
                    item.speed = item.speed > 0 ? (item.speed + now) / 2 : now;
                    item.lastReceived = item.received;
                }
            }
            list.revision++;
        }
    }

    ChoiceDialog {
        id: question

        // The download asked about; dropped when the question is closed without an answer.
        property var request: null

        onCancelled: {
            if (request) {
                list.drop(request);
                request = null;
            }
        }
        onClosed: if (list.main.screen === "page" && list.main.currentView) list.main.currentView.forceActiveFocus()
    }
}
