// SPDX-License-Identifier: GPL-3.0-only
//
// The parental PIN, asked over everything: four digit wheels for the remote. Up and Down turn a digit, OK or Right
// goes to the next, Left goes back, number keys type straight in; OK on the last digit checks. Digits show only on
// the wheel in focus, the others as dots. A wrong PIN shakes the row; after too many, the wheels rest until the
// pause is over. Back cancels. When choosing a PIN it is typed twice and then saved.

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI
import Sofa

FocusScope {
    id: pad

    // What the PIN is asked for ("Unlock Settings"); not used while choosing.
    property string title: ""
    property bool choosing: false
    // While choosing: the PIN typed the first time.
    property string first: ""
    property var digits: [0, 0, 0, 0]
    property var entered: [false, false, false, false]
    property int index: 0
    // A pause after too many wrong tries: the wheels ignore the keys.
    property bool resting: false
    // The right PIN was entered: the wheels show it for a moment.
    property bool finished: false
    property string status: ""
    property bool statusIsError: false
    property bool forgot: false
    // Called once with whether the PIN was entered (or chosen); replaced each time the pad opens.
    property var doneHandler: null
    // Nothing of what is behind shows through (Settings that were open while Sofa was out of sight).
    property bool hidesBehind: false

    visible: false
    z: 200
    // The keys stay with the pad while it is up, whatever closes behind it.
    onActiveFocusChanged: if (visible && !activeFocus) Qt.callLater(() => { if (pad.visible) pad.forceActiveFocus(); })

    // Asks for the PIN; `done(ok)` runs when it was entered (true) or the pad was left (false).
    function ask(title, done) {
        open(title, false, done);
        const wait = Lock.waitLeft();
        if (wait > 0) {
            rest();
        }
    }

    // Asks for a new PIN twice and saves it; `done(ok)` gets whether it was saved.
    function choose(done) {
        open("", true, done);
    }

    function open(title, choosing, done) {
        pad.title = title;
        pad.choosing = choosing;
        doneHandler = done;
        first = "";
        resting = false;
        finished = false;
        forgot = false;
        status = "";
        statusIsError = false;
        countdown.stop();
        clear();
        visible = true;
        forceActiveFocus();
    }

    function finish(ok) {
        if (!visible) {
            return;
        }
        countdown.stop();
        accept.stop();
        visible = false;
        const done = doneHandler;
        doneHandler = null;
        if (done) {
            done(ok);
        }
    }

    // Closes the pad without an answer's side effects other than "not entered" (Sofa left the screen).
    function cancel() {
        finish(false);
    }

    function clear() {
        digits = [0, 0, 0, 0];
        entered = [false, false, false, false];
        index = 0;
    }

    function say(text, error) {
        status = text;
        statusIsError = error;
        if (text !== "") {
            Accessible.announce(text);
        }
    }

    function turn(by) {
        const d = digits.slice();
        d[index] = (d[index] + by + 10) % 10;
        digits = d;
    }

    function type(digit) {
        const d = digits.slice();
        d[index] = digit;
        digits = d;
        next();
    }

    function next() {
        const e = entered.slice();
        e[index] = true;
        entered = e;
        if (index < 3) {
            index++;
        } else {
            submit();
        }
    }

    function submit() {
        const code = digits.join("");
        if (choosing) {
            if (first === "") {
                first = code;
                say("", false);
                clear();
            } else if (first === code) {
                if (Lock.choose(code)) {
                    succeed();
                } else {
                    first = "";
                    say(qsTr("The PIN could not be saved."), true);
                    clear();
                }
            } else {
                first = "";
                shake.restart();
                say(qsTr("Those didn't match. Choose a PIN again."), true);
                clear();
            }
            return;
        }
        const r = JSON.parse(Lock.check(code));
        if (r.result === "right") {
            succeed();
            return;
        }
        if (r.result === "wrong") {
            shake.restart();
            clear();
            if (r.fails >= 3) {
                forgot = true;
            }
            if (r.waitMs > 0) {
                rest();
            } else if (r.triesLeft <= 2) {
                say(r.triesLeft === 1 ? qsTr("Wrong PIN. 1 more try before a pause.")
                                      : qsTr("Wrong PIN. %1 more tries before a pause.").arg(r.triesLeft), true);
            } else {
                say(qsTr("Wrong PIN"), true);
            }
        } else {
            clear();
            rest();
        }
    }

    function succeed() {
        finished = true;
        accept.restart();
    }

    function rest() {
        resting = true;
        tick();
        countdown.restart();
    }

    function tick() {
        const left = Lock.waitLeft();
        if (left <= 0) {
            resting = false;
            countdown.stop();
            say(qsTr("Try again"), false);
            return;
        }
        const s = Math.ceil(left / 1000);
        say(qsTr("Too many tries. Try again in %1").arg(Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0")), true);
    }

    Timer {
        id: countdown
        interval: 1000
        repeat: true
        onTriggered: pad.tick()
    }

    Timer {
        id: accept
        interval: 240
        onTriggered: pad.finish(true)
    }

    BigscreenUI.BackHandler.enabled: visible
    BigscreenUI.BackHandler.onActivated: pad.finish(false)

    Keys.onPressed: event => {
        // Nothing under the pad gets a key while it is up.
        event.accepted = true;
        if (resting || finished) {
            return;
        }
        const key = event.key;
        if (key >= Qt.Key_0 && key <= Qt.Key_9) {
            type(key - Qt.Key_0);
        } else if (key === Qt.Key_Up) {
            turn(1);
        } else if (key === Qt.Key_Down) {
            turn(-1);
        } else if (key === Qt.Key_Left || key === Qt.Key_Backspace) {
            if (index > 0) {
                index--;
            }
        } else if (key === Qt.Key_Right) {
            if (index < 3) {
                next();
            }
        } else if ((key === Qt.Key_Return || key === Qt.Key_Enter || key === Qt.Key_Select) && !event.isAutoRepeat) {
            next();
        }
    }
    Keys.onReleased: event => event.accepted = true

    // What is behind is veiled, and presses don't reach it.
    Rectangle {
        anchors.fill: parent
        color: Qt.rgba(0, 0, 0, pad.hidesBehind ? 1 : 0.88)

        MouseArea {
            anchors.fill: parent
            acceptedButtons: Qt.AllButtons
            hoverEnabled: true
            onWheel: wheel => wheel.accepted = true
        }
    }

    Rectangle {
        id: card
        anchors.centerIn: parent
        width: column.implicitWidth + Kirigami.Units.gridUnit * 6
        height: column.implicitHeight + Kirigami.Units.gridUnit * 4
        radius: Kirigami.Units.gridUnit
        color: Kirigami.Theme.backgroundColor
        border.width: 1
        border.color: Qt.alpha(Kirigami.Theme.textColor, 0.15)
        Accessible.role: Accessible.Dialog
        Accessible.name: titleLabel.text
        Accessible.description: introLabel.text

        ColumnLayout {
            id: column
            anchors.centerIn: parent
            spacing: Kirigami.Units.largeSpacing

            Rectangle {
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: Kirigami.Units.iconSizes.huge
                Layout.preferredHeight: width
                radius: width / 2
                color: Qt.alpha(Kirigami.Theme.highlightColor, 0.16)

                Kirigami.Icon {
                    anchors.centerIn: parent
                    width: Kirigami.Units.iconSizes.medium
                    height: width
                    source: "object-locked"
                    color: Kirigami.Theme.highlightColor
                    Accessible.ignored: true
                }
            }
            BigscreenUI.Label {
                id: titleLabel
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: Kirigami.Units.gridUnit * 30
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: !pad.choosing ? pad.title : pad.first === "" ? qsTr("Choose a PIN") : qsTr("Enter it again")
                type: BigscreenUI.Label.Title
                Accessible.role: Accessible.Heading
            }
            BigscreenUI.Label {
                id: introLabel
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: Kirigami.Units.gridUnit * 30
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: !pad.choosing ? qsTr("Enter the parental PIN.")
                    : pad.first === "" ? qsTr("Four digits. You'll enter them twice.") : qsTr("To be sure it's the PIN you meant.")
                color: Kirigami.Theme.disabledTextColor
            }

            Row {
                id: wheels
                Layout.alignment: Qt.AlignHCenter
                Layout.topMargin: Kirigami.Units.gridUnit
                spacing: Kirigami.Units.gridUnit
                opacity: pad.resting ? 0.35 : 1

                transform: Translate { id: shift }
                SequentialAnimation {
                    id: shake
                    NumberAnimation { target: shift; property: "x"; from: 0; to: 26; duration: 60 }
                    NumberAnimation { target: shift; property: "x"; to: -26; duration: 80 }
                    NumberAnimation { target: shift; property: "x"; to: 18; duration: 80 }
                    NumberAnimation { target: shift; property: "x"; to: -18; duration: 80 }
                    NumberAnimation { target: shift; property: "x"; to: 8; duration: 60 }
                    NumberAnimation { target: shift; property: "x"; to: 0; duration: 60 }
                }

                Repeater {
                    model: 4

                    delegate: Rectangle {
                        id: wheel
                        required property int index
                        readonly property bool current: pad.index === index && !pad.finished
                        readonly property int value: pad.digits[index]
                        width: Kirigami.Units.gridUnit * 5
                        height: Kirigami.Units.gridUnit * 7
                        radius: Kirigami.Units.gridUnit
                        color: pad.finished || current ? Kirigami.Theme.highlightColor : Qt.alpha(Kirigami.Theme.textColor, 0.08)
                        scale: current ? 1.08 : 1
                        // One name per wheel and its digit as its value, said as it turns: there is no other way to
                        // know what is set.
                        Accessible.role: Accessible.SpinBox
                        Accessible.name: qsTr("Digit %1 of 4").arg(index + 1)
                        Accessible.description: String(value)
                        // The wheel in use has the focus, so a screen reader follows it; the keys go on to the pad.
                        focus: current

                        Behavior on scale {
                            NumberAnimation { duration: Kirigami.Units.shortDuration }
                        }

                        Column {
                            anchors.centerIn: parent
                            spacing: 0

                            BigscreenUI.Label {
                                anchors.horizontalCenter: parent.horizontalCenter
                                text: wheel.current ? (wheel.value + 1) % 10 : " "
                                color: Kirigami.Theme.highlightedTextColor
                                opacity: 0.6
                                Accessible.ignored: true
                            }
                            BigscreenUI.Label {
                                anchors.horizontalCenter: parent.horizontalCenter
                                text: pad.finished ? "●" : wheel.current ? wheel.value : pad.entered[wheel.index] ? "●" : "–"
                                font.pixelSize: Kirigami.Units.gridUnit * 3
                                font.bold: true
                                color: pad.finished || wheel.current ? Kirigami.Theme.highlightedTextColor
                                     : pad.entered[wheel.index] ? Kirigami.Theme.textColor : Kirigami.Theme.disabledTextColor
                                Accessible.ignored: true
                            }
                            BigscreenUI.Label {
                                anchors.horizontalCenter: parent.horizontalCenter
                                text: wheel.current ? (wheel.value + 9) % 10 : " "
                                color: Kirigami.Theme.highlightedTextColor
                                opacity: 0.6
                                Accessible.ignored: true
                            }
                        }
                    }
                }
            }

            BigscreenUI.Label {
                Layout.alignment: Qt.AlignHCenter
                Layout.topMargin: Kirigami.Units.gridUnit
                Layout.preferredWidth: Kirigami.Units.gridUnit * 30
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                // Keeps its line when empty, so nothing moves.
                text: pad.status !== "" ? pad.status : " "
                color: pad.statusIsError ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.disabledTextColor
                Accessible.name: pad.status
                Accessible.role: Accessible.AlertMessage
            }
            BigscreenUI.Label {
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: Kirigami.Units.gridUnit * 30
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: pad.forgot ? qsTr("Forgot it? Deleting the file %1 on this computer removes the PIN.").arg(Lock.filePath())
                                 : qsTr("▲ ▼ change a digit  ·  OK next  ·  number keys work too")
                type: BigscreenUI.Label.Small
                color: Kirigami.Theme.disabledTextColor
            }
        }
    }
}
