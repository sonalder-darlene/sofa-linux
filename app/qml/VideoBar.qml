// SPDX-License-Identifier: GPL-3.0-only
//
// The control bar over a page's video in full screen, laid out as KDE's TV apps lay out their controls over what
// plays: the timeline with the times at its ends, under it back 10 seconds, play or pause, forward 10 seconds, and on
// the right subtitles (when the video has tracks), speed, another player, video info, the pointer and the way out; the name of the button in
// focus under the row. It goes after five seconds without a key. For a long video left part-way, "Continue from …?"
// shows above the buttons for 15 seconds, with the focus.
//
// The keys come from the window, not through the focus (key()): a page in full screen can take the focus at any
// time, and the remote must not follow it there. Left and Right move between buttons; on the timeline they move a
// target in steps of 10 seconds, growing to a minute while held, and the video goes there 0.7 seconds after the last
// step, or at once with OK.

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI

Item {
    id: bar

    // The video controls of the page in full screen (a VideoControl).
    property QtObject video: null
    property bool shown: false
    // The item the keys act on: the timeline or a button.
    property Item current: playPause
    // The button the focus was on last, for Down from the timeline.
    property Item lastButton: playPause

    // On the timeline: a target is being moved, and where it is.
    property bool scrubbing: false
    property real target: 0
    property int scrubDir: 0
    property int scrubSteps: 0
    // OK went down on a button of the bar (its release presses it).
    property bool okDown: false
    // "Continue from": the place offered (seconds), -1 for none.
    property real resumeAt: -1

    readonly property real position: video ? video.position : 0
    readonly property real duration: video ? video.duration : 0

    // A command for the page's video; `value` is NaN when it has none.
    signal command(string cmd, real value)
    signal pointerRequested()
    signal playInRequested()
    signal infoRequested()
    signal exitRequested()

    // Brings the bar up, or keeps it up five more seconds. When it comes up, the focus goes to play/pause, or to the
    // timeline when `scrub`.
    function show(scrub) {
        const was = shown;
        shown = true;
        if (!was) {
            okDown = false;
            focusOn(scrub ? seek : playPause);
        }
        hideTimer.restart();
    }

    function hide() {
        if (scrubbing) {
            commit();
        }
        repeatTimer.stop();
        hideTimer.stop();
        okDown = false;
        shown = false;
    }

    // "Continue from …?" above the buttons, with the focus, for 15 seconds: the bar stays up as long.
    function offerResume(seconds) {
        resumeAt = seconds;
        show(false);
        focusOn(resume);
        hideTimer.restart();
        resumeTimer.restart();
    }

    // The offer goes: taken, its time is up, the video got there, or full screen ended.
    function clearResume() {
        resumeTimer.stop();
        if (current === resume) {
            focusOn(playPause);
        }
        resumeAt = -1;
    }

    function focusOn(item) {
        current = item;
        if (item !== seek && item !== resume) {
            lastButton = item;
        }
        item.forceActiveFocus();
    }

    function buttons() {
        const out = [];
        for (let i = 0; i < row.children.length; i++) {
            const child = row.children[i];
            if (child.objectName !== "" && child.visible) {
                out.push(child);
            }
        }
        return out;
    }

    // A key of the remote while the bar is up.
    function key(k, pressed) {
        if (!shown) {
            return;
        }
        hideTimer.restart();
        const dir = k === Qt.Key_Left ? -1 : k === Qt.Key_Right ? 1 : 0;
        if (dir !== 0 && current === seek) {
            if (pressed) {
                scrubDir = dir;
                scrubSteps = 0;
                scrubStep();
                repeatTimer.interval = 500;
                repeatTimer.restart();
            } else {
                repeatTimer.stop();
            }
        } else if (dir !== 0) {
            if (pressed && current !== resume) {
                const list = buttons();
                const i = list.indexOf(current) + dir;
                if (i >= 0 && i < list.length) {
                    focusOn(list[i]);
                }
            }
        } else if (k === Qt.Key_Up) {
            if (pressed && current !== seek) {
                focusOn(seek);
            }
        } else if (k === Qt.Key_Down) {
            if (pressed && current === seek) {
                repeatTimer.stop();
                focusOn(lastButton.visible ? lastButton : playPause);
            } else if (pressed && current === resume) {
                focusOn(playPause);
            }
        } else if (k === Qt.Key_Return || k === Qt.Key_Enter || k === Qt.Key_Select) {
            if (current === seek) {
                if (pressed && scrubbing) {
                    commit();
                }
            } else if (pressed) {
                okDown = true;
            } else if (okDown) {
                okDown = false;
                current.clicked();
            }
        }
    }

    // One step of the target along the timeline.
    function scrubStep() {
        if (!video || duration <= 0) {
            return;
        }
        if (!scrubbing) {
            target = position;
            scrubbing = true;
        }
        target = Math.max(0, Math.min(duration, target + scrubDir * video.scrubStep(scrubSteps, duration)));
        scrubSteps++;
        commitTimer.restart();
        hideTimer.restart();
    }

    // The video goes to the target.
    function commit() {
        commitTimer.stop();
        if (scrubbing) {
            seek.heardAt = target;
            scrubbing = false;
            bar.command("seekTo", target);
        }
    }

    onVideoChanged: {
        hide();
        clearResume();
    }
    // Once the video is at the offered place (played or moved there), there is nothing left to continue, and the bar
    // goes as it would without the offer.
    onPositionChanged: {
        if (resumeAt >= 0 && position >= resumeAt) {
            clearResume();
            if (shown) {
                hideTimer.restart();
            }
        }
    }

    Timer {
        id: hideTimer
        interval: bar.resumeAt >= 0 ? 15000 : 5000
        onTriggered: bar.hide()
    }
    // A held Left or Right steps on by itself, as a held key repeats.
    Timer {
        id: repeatTimer
        repeat: true
        onTriggered: {
            interval = 50;
            bar.scrubStep();
        }
    }
    Timer {
        id: resumeTimer
        interval: 15000
        onTriggered: bar.clearResume()
    }
    Timer {
        id: commitTimer
        interval: 700
        onTriggered: bar.commit()
    }

    visible: opacity > 0
    opacity: shown ? 1 : 0
    Behavior on opacity {
        NumberAnimation { duration: Kirigami.Units.shortDuration }
    }

    Rectangle {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: Math.round(parent.height * 0.4)
        gradient: Gradient {
            GradientStop { position: 0; color: "transparent" }
            GradientStop { position: 0.45; color: Qt.rgba(0, 0, 0, 0.6) }
            GradientStop { position: 1; color: Qt.rgba(0, 0, 0, 0.85) }
        }
    }

    ColumnLayout {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.leftMargin: BigscreenUI.Units.horizontalScreenMarginFor(bar.width)
        anchors.rightMargin: BigscreenUI.Units.horizontalScreenMarginFor(bar.width)
        anchors.bottomMargin: BigscreenUI.Units.verticalScreenMarginFor(bar.height)
        spacing: Kirigami.Units.largeSpacing
        // Light text and controls over the video, whatever the colour scheme.
        Kirigami.Theme.colorSet: Kirigami.Theme.Complementary
        Kirigami.Theme.inherit: false

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.gridUnit

            BigscreenUI.Label {
                Layout.minimumWidth: Kirigami.Units.gridUnit * 4
                text: bar.video ? bar.video.timeLabel(bar.scrubbing ? bar.target : bar.position) : ""
                type: BigscreenUI.Label.Heading
                font.features: ({ "tnum": 1 })
                Accessible.ignored: true
            }

            BigscreenUI.SeekBar {
                id: seek
                Layout.fillWidth: true
                from: 0
                to: Math.max(1, bar.duration)
                value: bar.scrubbing ? bar.target : bar.position
                enabled: bar.duration > 0
                Accessible.name: qsTr("Position in the video")
                // Where it is, said when the timeline gets the focus and at each step (not every second as it plays).
                property real heardAt: 0
                onActiveFocusChanged: if (activeFocus) heardAt = bar.position
                Accessible.description: !bar.video || bar.duration <= 0 ? ""
                    : qsTr("%1 of %2").arg(bar.video.timeLabel(bar.scrubbing ? bar.target : heardAt)).arg(bar.video.timeLabel(bar.duration))
                // A mouse or a touch on the timeline goes there at once.
                onMoved: {
                    bar.scrubbing = false;
                    bar.command("seekTo", value);
                    bar.show(false);
                }
            }

            BigscreenUI.Label {
                Layout.minimumWidth: Kirigami.Units.gridUnit * 4
                horizontalAlignment: Text.AlignRight
                //: In place of the length of a live video
                text: !bar.video ? "" : bar.duration > 0 ? bar.video.timeLabel(bar.duration) : qsTr("LIVE")
                type: BigscreenUI.Label.Heading
                color: Kirigami.Theme.disabledTextColor
                font.features: ({ "tnum": 1 })
                Accessible.ignored: true
            }
        }

        BigscreenUI.Button {
            id: resume
            visible: bar.resumeAt >= 0
            text: bar.video && bar.resumeAt >= 0 ? qsTr("Continue from %1?").arg(bar.video.timeLabel(bar.resumeAt)) : ""
            Accessible.name: text
            onPressed: {
                bar.current = this;
                bar.show(false);
            }
            onClicked: {
                const at = bar.resumeAt;
                bar.clearResume();
                bar.command("seekTo", at);
            }
        }

        RowLayout {
            id: row
            Layout.fillWidth: true
            spacing: Kirigami.Units.largeSpacing * 2

            component BarButton: BigscreenUI.RoundButton {
                Accessible.name: text
                // A mouse or a touch on a button keeps the bar up, and the keys go on from it.
                onPressed: {
                    bar.current = this;
                    bar.lastButton = this;
                    bar.show(false);
                }
            }

            BarButton {
                objectName: "rewind"
                icon.name: "media-seek-backward"
                text: qsTr("Back 10 seconds")
                onClicked: bar.command("seekBy", -10)
            }
            BarButton {
                id: playPause
                objectName: "playPause"
                readonly property bool paused: !bar.video || bar.video.paused
                icon.name: paused ? "media-playback-start" : "media-playback-pause"
                text: qsTr("Play or pause")
                Accessible.description: paused ? qsTr("Paused") : qsTr("Playing")
                onClicked: bar.command("toggle", NaN)
            }
            BarButton {
                objectName: "forward"
                icon.name: "media-seek-forward"
                text: qsTr("Forward 10 seconds")
                onClicked: bar.command("seekBy", 10)
            }

            Item {
                Layout.fillWidth: true
            }

            BarButton {
                id: subtitles
                objectName: "subtitles"
                icon.name: "add-subtitle"
                text: qsTr("Subtitles")
                // Hidden without text tracks; kept while it has the focus, so the focus never falls out of the bar.
                visible: (bar.video !== null && bar.video.subtitleTracks > 0) || bar.current === subtitles
                checked: bar.video !== null && bar.video.subtitlesOn
                onClicked: bar.command("subs", NaN)
            }
            BigscreenUI.Button {
                id: speed
                objectName: "speed"
                readonly property real rate: bar.video ? bar.video.rate : 1
                text: bar.video ? bar.video.rateLabel(rate) : ""
                Accessible.name: qsTr("Playback speed")
                Accessible.description: text
                onPressed: {
                    bar.current = this;
                    bar.lastButton = this;
                    bar.show(false);
                }
                onClicked: bar.command("rate", bar.video.nextRate(rate))
            }
            BarButton {
                objectName: "playIn"
                icon.name: "applications-multimedia"
                text: qsTr("Play in…")
                onClicked: bar.playInRequested()
            }
            BarButton {
                objectName: "info"
                icon.name: "documentinfo"
                text: qsTr("Video info")
                onClicked: bar.infoRequested()
            }
            BarButton {
                objectName: "pointer"
                icon.name: "input-mouse"
                //: A button: the on-screen mouse pointer, to use the video's own controls
                text: qsTr("Pointer")
                onClicked: bar.pointerRequested()
            }
            BarButton {
                objectName: "exit"
                icon.name: "view-restore"
                text: qsTr("Exit fullscreen")
                onClicked: bar.exitRequested()
            }
        }

        // The name of the button in focus, as under the menu's buttons.
        BigscreenUI.Label {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            text: bar.current === seek || bar.current === resume ? "" : bar.current === speed ? qsTr("Playback speed") : bar.current.text
            opacity: text.length > 0 ? 1 : 0
            color: Kirigami.Theme.disabledTextColor
            Accessible.ignored: true
        }
    }
}
