// SPDX-License-Identifier: GPL-3.0-only
//
// Video info, over a page's video in full screen: what the video shows, for someone who wonders why it looks soft
// or stutters. The size of its picture, the frames decoded and dropped, its frame rate, which common codecs the
// engine decodes in hardware at that size, the window and screen sizes, and how the page lays the video out. Read
// again every second while it is up; the control bar's button shows and hides it.

import QtQuick
import QtWebEngine
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI

Rectangle {
    id: info

    // The browser window.
    required property var main
    // The page in full screen; null when none is.
    property var view: null
    // The frames are being asked: round `round`, since `askedAt` (ms). A frame that never answers (it went away)
    // holds a round at most `patience` ms; its late answers then count for nothing.
    property bool busy: false
    property int round: 0
    property double askedAt: 0
    readonly property int patience: 5000

    function toggle() {
        if (visible) {
            hide();
            return;
        }
        text.text = qsTr("Reading video info…");
        visible = true;
        read();
        refresh.restart();
    }

    function hide() {
        visible = false;
        refresh.stop();
    }

    // Asks every frame of the page about its video; the answers go to tell().
    function read() {
        const page = view;
        if (!page || (busy && Date.now() - askedAt < patience)) {
            return;
        }
        const script = page.video.call("info", NaN, "", "");
        if (script === "") {
            return;
        }
        busy = true;
        askedAt = Date.now();
        const mine = ++round;
        const answers = [];
        let waiting = 0;
        const ask = frame => {
            waiting++;
            frame.runJavaScript(script, WebEngineScript.ApplicationWorld, answer => {
                if (mine !== info.round) {
                    return;
                }
                if (typeof answer === "string" && answer !== "") {
                    answers.push(answer);
                }
                if (--waiting === 0) {
                    busy = false;
                    if (info.visible && info.view === page) {
                        tell(page.video.videoInfo(answers.join("\n")));
                    }
                }
            });
            for (const child of frame.children) {
                ask(child);
            }
        };
        ask(page.mainFrame);
    }

    // Shows what the page said; until it says something, "Reading video info…" stays.
    function tell(found) {
        if (found === "") {
            return;
        }
        const video = JSON.parse(found);
        const lines = [qsTr("Video: %1 × %2").arg(video.width).arg(video.height)];
        if (video.frames !== null) {
            lines.push(qsTr("Frames shown: %1, dropped: %2").arg(video.frames).arg(video.dropped));
        }
        lines.push(video.rate !== "" ? qsTr("Frame rate: %1 per second").arg(video.rate)
                   : video.measured ? qsTr("Frame rate: unknown") : qsTr("Frame rate: measuring…"));
        if (video.codecs) {
            lines.push(qsTr("Hardware decoding available for: %1")
                       .arg(video.hardware.length > 0 ? video.hardware.join(", ") : qsTr("none of H.264, VP9, AV1, HEVC")));
            if (video.software.length > 0) {
                lines.push(qsTr("Software only, in the browser engine's own decoder: %1").arg(video.software.join(", ")));
            }
        }
        lines.push(qsTr("An indication from this computer, not proof of what this video uses."));
        lines.push("");
        const scale = Screen.devicePixelRatio;
        lines.push(qsTr("Display: window %1 × %2, panel %3 × %4")
                   .arg(Math.round(main.width * scale)).arg(Math.round(main.height * scale))
                   .arg(Math.round(Screen.width * scale)).arg(Math.round(Screen.height * scale)));
        lines.push(qsTr("Page: screen %1 × %2, pixel ratio %3, viewport %4, video width %5 (CSS px)")
                   .arg(video.screenWidth).arg(video.screenHeight).arg(video.ratio).arg(video.viewport)
                   .arg(video.videoWidth));
        text.text = lines.join("\n");
    }

    visible: false
    width: text.implicitWidth + Kirigami.Units.gridUnit * 3
    height: text.implicitHeight + Kirigami.Units.gridUnit * 2
    radius: Kirigami.Units.cornerRadius
    color: Qt.rgba(0, 0, 0, 0.8)
    Accessible.role: Accessible.StaticText
    Accessible.name: text.text

    Timer {
        id: refresh
        interval: 1000
        repeat: true
        onTriggered: info.read()
    }

    BigscreenUI.Label {
        id: text
        anchors.centerIn: parent
        color: "white"
        lineHeight: 1.2
        Accessible.ignored: true
    }
}
