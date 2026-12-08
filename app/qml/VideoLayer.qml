// SPDX-License-Identifier: GPL-3.0-only
//
// Sofa's controls over a page in full screen: the control bar at the bottom (VideoBar), a
// "Playing at 2x" sign at the top right while OK is held, and notices at the top, where they are seen over a video
// (one that stays while the video is stuck loading, and the short ones that otherwise show at the bottom), and Video
// info at the top left while the bar's button has it up.
//
// With the bar hidden, Left and Right seek ten seconds, OK or Up or Down bring the bar up, OK held plays at double
// speed, Back leaves full screen; with the bar up the keys are the bar's and Back hides it. The bar's "Pointer"
// button gives the page its own controls back and the arrows to Sofa's pointer, until Back. The rules live in the
// tab's VideoControl; this shows what it says.

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI
import Sofa

Item {
    id: layer

    // The browser window.
    required property var main
    // Sofa's menu or a dialog is over the video.
    property bool covered: false

    readonly property var view: main.currentView
    readonly property QtObject video: view ? view.video : null
    // A page is in full screen, in front.
    readonly property bool active: main.screen === "page" && video !== null && video.fullScreen
    // The arrows and OK are the pointer's, over the page's own controls.
    readonly property bool pointerMode: active && video.pointerMode

    // "Always play in another app": this full screen's video was handed over, or tried.
    property bool handedOver: false
    // "Continue from": this full screen's video was looked up.
    property bool resumeOffered: false

    // The notice that stays until taken away ("" for none), and whether a timed one is up over it.
    property string lasting: ""
    property bool timed: false

    // A remote key while a page is in full screen: whether the controls took it.
    function key(k, pressed) {
        return active && video.key(k, pressed);
    }

    // A remote key, still down, repeated while a page is in full screen.
    function keyRepeated(k) {
        if (active) {
            video.keyRepeated(k);
        }
    }

    // Shows `text` at the top for a few seconds, more for a longer text.
    function notice(text) {
        timed = true;
        noticeLabel.text = text;
        noticeTimer.interval = video ? video.noticeTime(text) : 5000;
        noticeTimer.restart();
    }

    // A notice that stays until `text` is "". A timed one goes over it, and it comes back after that one.
    function lastingNotice(text) {
        lasting = text;
        if (!timed) {
            noticeLabel.text = text;
        }
    }

    // A real pointer moved or pressed over the video: the bar comes up, as it does for a key.
    function realPointerUsed() {
        if (active && !pointerMode && !covered) {
            bar.show(false);
        }
    }

    // "Continue from": where a long video is gets kept, and a place kept from before is offered once per full screen.
    function rememberPlace() {
        if (!active || video.duration <= 0) {
            return;
        }
        const url = view.url.toString();
        if (!resumeOffered) {
            resumeOffered = true;
            const at = Resume.offer(url, video.position, main.privateMode);
            if (at >= 0 && !covered) {
                bar.offerResume(at);
            }
        }
        Resume.remember(url, video.position, video.duration, video.paused, main.privateMode);
    }

    function reset() {
        bar.hide();
        bar.clearResume();
        resumeOffered = false;
        info.hide();
        handedOver = false;
        fast.visible = false;
        holdTimer.stop();
        noticeTimer.stop();
        timed = false;
        lasting = "";
        noticeLabel.text = "";
    }

    visible: active
    // Full screen begins without Sofa's pointer on screen, and ends with the controls gone.
    onActiveChanged: active ? main.pointerView.reset() : reset()
    // A hold of OK doesn't outlast what covers the video or hides the window: its release may never come.
    onCoveredChanged: if (covered && video) video.stopFast()

    Connections {
        target: layer.main.host
        function onWindowShownChanged() {
            if (!layer.main.host.windowShown && layer.video) {
                layer.video.stopFast();
            }
        }
    }

    Connections {
        target: layer.video
        function onBarWanted(scrub) {
            bar.show(scrub);
        }
        function onBarUnwanted() {
            bar.hide();
        }
        function onFastSign(on) {
            fast.visible = on;
            if (on) {
                fast.Accessible.announce(fastLabel.text);
            }
        }
        function onHoldWatched() {
            holdTimer.restart();
        }
        function onPointerKey(key, pressed) {
            layer.main.pointerView.key(key, pressed);
        }
        function onBarKey(key, pressed) {
            bar.key(key, pressed);
        }
        // "Always play in another app": once per full screen, when the video has really started.
        function onPositionChanged() {
            layer.rememberPlace();
            const video = layer.video;
            if (layer.active && !layer.handedOver && !layer.covered && Session.value("force_external_player") === "true"
                    && Players.goesByItself(video.position, video.duration, video.paused)) {
                layer.handedOver = true;
                layer.main.playElsewhere(true);
            }
        }
        function onPausedChanged() {
            layer.rememberPlace();
        }
        function onStillLoading(on) {
            layer.lastingNotice(on ? qsTr("The video is still loading. The site may be slow or out of reach.") : "");
        }
        function onPointerModeChanged() {
            if (!layer.video.pointerMode) {
                layer.main.pointerView.reset();
            }
        }
    }

    // While OK is down from a press that may become a hold.
    Timer {
        id: holdTimer
        interval: 100
        repeat: true
        onTriggered: {
            if (layer.video && layer.video.watchingHold()) {
                layer.video.okHeld();
            } else {
                stop();
            }
        }
    }

    // Whether the video is stuck loading, looked at once a second.
    Timer {
        interval: 1000
        repeat: true
        running: layer.active
        onTriggered: layer.video.tick(layer.main.host.windowShown)
    }

    Timer {
        id: noticeTimer
        onTriggered: {
            layer.timed = false;
            noticeLabel.text = layer.lasting;
        }
    }

    VideoBar {
        id: bar
        anchors.fill: parent
        video: layer.active ? layer.video : null
        onShownChanged: {
            if (layer.video) {
                layer.video.setBarShown(shown);
            }
            // The focus goes back to the page with the bar, so a keyboard's other keys reach it.
            if (!shown && layer.active && !layer.covered) {
                layer.view.forceActiveFocus();
            }
        }
        onCommand: (cmd, value) => layer.view.videoCommand(cmd, value, "")
        onPointerRequested: layer.video.usePointer()
        onPlayInRequested: layer.main.playElsewhere(false)
        onInfoRequested: info.toggle()
        onExitRequested: layer.main.leaveFullScreen(layer.view)
    }

    // Video info, top left, until its button is pressed again or full screen ends.
    VideoInfo {
        id: info
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.topMargin: BigscreenUI.Units.verticalScreenMarginFor(layer.height)
        anchors.leftMargin: BigscreenUI.Units.horizontalScreenMarginFor(layer.width)
        main: layer.main
        view: layer.active ? layer.view : null
    }

    // "Playing at 2x", top right, while OK is held: the bar is hidden then, and the sign is all there is.
    Rectangle {
        id: fast
        visible: false
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.topMargin: BigscreenUI.Units.verticalScreenMarginFor(layer.height)
        anchors.rightMargin: BigscreenUI.Units.horizontalScreenMarginFor(layer.width)
        width: fastLabel.implicitWidth + Kirigami.Units.gridUnit * 2
        height: fastLabel.implicitHeight + Kirigami.Units.gridUnit
        radius: Kirigami.Units.cornerRadius
        color: Qt.rgba(0, 0, 0, 0.8)
        Accessible.role: Accessible.AlertMessage
        Accessible.name: fastLabel.text

        BigscreenUI.Label {
            id: fastLabel
            anchors.centerIn: parent
            text: qsTr("Playing at %1").arg(layer.video ? layer.video.rateLabel(2) : "")
            color: "white"
            type: BigscreenUI.Label.Heading
            Accessible.ignored: true
        }
    }

    // A message about the video, top centre: a notice at the bottom is easy to miss over a video.
    Rectangle {
        visible: noticeLabel.text !== ""
        anchors.top: parent.top
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.topMargin: BigscreenUI.Units.verticalScreenMarginFor(layer.height) * 2
        width: Math.min(noticeLabel.implicitWidth, layer.width * 0.8) + Kirigami.Units.gridUnit * 3
        height: noticeLabel.height + Kirigami.Units.gridUnit * 2
        radius: Kirigami.Units.cornerRadius
        color: Qt.rgba(0, 0, 0, 0.9)
        Accessible.role: Accessible.AlertMessage
        Accessible.name: noticeLabel.text

        BigscreenUI.Label {
            id: noticeLabel
            anchors.centerIn: parent
            width: Math.min(implicitWidth, layer.width * 0.8)
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            color: "white"
            type: BigscreenUI.Label.Heading
            Accessible.ignored: true
        }
    }
}
