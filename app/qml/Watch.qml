// SPDX-License-Identifier: GPL-3.0-only
//
// Watch: finds the page's main video, in whichever frame it is, starts it and puts it in full screen, where Sofa's
// video controls take over. Every frame says what its largest video is, and the largest of them all is the one.
// A page may go to full screen only on a press of the user's, so Watch presses the middle of the video for real,
// as the pointer would, and then asks the video's frame for full screen.

import QtQuick
import QtWebEngine

Item {
    id: watch

    // The browser window.
    required property var main
    // A search is on: a second press waits for it.
    property bool busy: false
    // The view and the frame of the video that was pressed, until full screen is asked for.
    property var pressedView: null
    property string pressedFrame: ""

    function start() {
        const view = main.currentView;
        if (!view || busy || view.isFullScreen) {
            return;
        }
        const script = view.video.call("locate", NaN, "", "");
        if (script === "") {
            return;
        }
        busy = true;
        // Each answer with the way to its frame: the indexes of the frames to go through, from the top.
        const found = [];
        let waiting = 0;
        const ask = (frame, path) => {
            waiting++;
            frame.runJavaScript(script, WebEngineScript.ApplicationWorld, answer => {
                if (typeof answer === "string" && answer !== "") {
                    found.push({ answer: answer, path: path });
                }
                if (--waiting === 0) {
                    chosen(view, found);
                }
            });
            frame.children.forEach((child, i) => ask(child, path.concat([i])));
        };
        ask(view.mainFrame, []);
    }

    // Every frame has answered.
    function chosen(view, found) {
        // The tab may have been closed, or left, meanwhile.
        if (!view || main.currentView !== view) {
            busy = false;
            return;
        }
        const zoom = view.zoomFactor > 0 ? view.zoomFactor : 1;
        const width = view.width / zoom;
        const height = view.height / zoom;
        const best = view.video.watchChoice(found.map(f => f.answer).join("\n"), width, height);
        const entry = found.find(f => f.answer === best);
        if (best === "" || !entry) {
            busy = false;
            main.notify(qsTr("No video found on this page."));
            return;
        }
        // Where the video's frame is in the window: each frame on the way says where the next one is in it.
        const offsets = [];
        const step = (frame, i) => {
            if (i === entry.path.length) {
                press(view, best, offsets, width, height, zoom);
                return;
            }
            const script = view.video.call("where", entry.path[i], "", "");
            frame.runJavaScript(script, WebEngineScript.ApplicationWorld, answer => {
                offsets.push(typeof answer === "string" ? answer : "");
                const next = frame.children[entry.path[i]];
                if (next) {
                    step(next, i + 1);
                } else {
                    busy = false;
                }
            });
        };
        step(view.mainFrame, 0);
    }

    function press(view, best, offsets, width, height, zoom) {
        busy = false;
        if (!view || main.currentView !== view) {
            return;
        }
        const at = view.video.watchPress(best, offsets.join("\n"), width, height).split(",");
        if (at.length === 2) {
            const x = Number(at[0]) * zoom;
            const y = Number(at[1]) * zoom;
            main.host.mouse(view, 0, x, y);
            main.host.mouse(view, 1, x, y);
            main.host.mouse(view, 2, x, y);
        }
        pressedView = view;
        pressedFrame = view.video.watchFrame(best);
        goTimer.restart();
    }

    // A moment after the press, so the page has seen it.
    Timer {
        id: goTimer
        interval: 150
        onTriggered: {
            if (watch.pressedView && watch.main.currentView === watch.pressedView) {
                watch.pressedView.videoCommand("go", NaN, watch.pressedFrame);
            }
            watch.pressedView = null;
        }
    }
}
