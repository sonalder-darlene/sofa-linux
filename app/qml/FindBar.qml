// SPDX-License-Identifier: GPL-3.0-only
//
// Find in page: a field for the words, "3 of 12", previous match, next match and close, along the top of the page.
// The engine marks the matches on the page itself; the bar only drives it. Typing searches after a short pause (each
// key of an on-screen keyboard doesn't start the search over); Up or Down from the field goes to the buttons, so the
// remote alone steps through the matches. Back closes the bar and takes the marks off.

import QtQuick
import QtQuick.Layouts
import QtWebEngine
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI

FocusScope {
    id: bar

    // The page in sight, or null.
    property var view: null
    property bool showing: false
    // What the count says: "" before a search, else the match in focus (from 1) and how many there are.
    property int active: 0
    property int total: -1

    // The focus goes back to the page.
    signal closed()

    function open() {
        showing = true;
        total = -1;
        field.selectAll();
        field.forceActiveFocus();
    }

    function close() {
        if (!showing) {
            return;
        }
        pause.stop();
        showing = false;
        total = -1;
        if (view) {
            view.findText("");
        }
        closed();
    }

    function search() {
        pause.stop();
        if (!view) {
            return;
        }
        if (field.text === "") {
            total = -1;
            view.findText("");
        } else {
            view.findText(field.text);
        }
    }

    function step(forward) {
        if (!view || field.text === "") {
            return;
        }
        view.findText(field.text, forward ? 0 : WebEngineView.FindBackward);
    }

    visible: showing
    width: Math.min(parent.width - Kirigami.Units.gridUnit * 4, Kirigami.Units.gridUnit * 44)
    height: box.implicitHeight
    anchors.top: parent.top
    anchors.topMargin: Kirigami.Units.gridUnit * 2
    anchors.horizontalCenter: parent.horizontalCenter

    // Another page in sight, or a new page in this one: the bar goes, as its matches would.
    onViewChanged: close()
    Connections {
        target: bar.view
        function onLoadingChanged(info) {
            if (info.status === WebEngineLoadingInfo.LoadStartedStatus) {
                bar.close();
            }
        }
        function onFindTextFinished(result) {
            bar.active = result.activeMatch;
            bar.total = result.numberOfMatches;
            // The count is said as it comes, wherever the focus is (the field or a button).
            if (bar.showing && count.text !== "") {
                count.Accessible.announce(count.text);
            }
        }
    }

    Timer {
        id: pause
        interval: 250
        onTriggered: bar.search()
    }

    Keys.onEscapePressed: close()
    Keys.onBackPressed: close()
    BigscreenUI.BackHandler.enabled: showing && bar.activeFocus
    BigscreenUI.BackHandler.onActivated: close()

    Rectangle {
        anchors.fill: parent
        radius: Kirigami.Units.cornerRadius * 2
        color: Kirigami.Theme.backgroundColor
        border.color: Kirigami.Theme.disabledTextColor
        border.width: 1
    }

    RowLayout {
        id: box
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.leftMargin: Kirigami.Units.gridUnit
        anchors.rightMargin: Kirigami.Units.largeSpacing
        spacing: Kirigami.Units.largeSpacing
        Kirigami.Theme.colorSet: Kirigami.Theme.Window
        Kirigami.Theme.inherit: false

        Kirigami.Icon {
            Layout.preferredWidth: Kirigami.Units.iconSizes.smallMedium
            Layout.preferredHeight: Layout.preferredWidth
            source: "edit-find"
            color: Kirigami.Theme.disabledTextColor
            Accessible.ignored: true
        }

        BigscreenUI.TextField {
            id: field
            Layout.fillWidth: true
            Layout.topMargin: Kirigami.Units.largeSpacing
            Layout.bottomMargin: Kirigami.Units.largeSpacing
            placeholderText: qsTr("Find in page")
            inputMethodHints: Qt.ImhNoPredictiveText
            EnterKey.type: Qt.EnterKeySearch
            Accessible.name: qsTr("Find in page")
            onTextEdited: pause.restart()
            // The focus stays in the field after Enter.
            onAccepted: bar.search()
            Keys.onUpPressed: nextButton.forceActiveFocus()
            Keys.onDownPressed: nextButton.forceActiveFocus()
        }

        BigscreenUI.Label {
            id: count
            text: field.text === "" || bar.total < 0 ? ""
                  : bar.total === 0 ? qsTr("No matches")
                  : qsTr("%1 of %2").arg(bar.active).arg(bar.total)
            color: Kirigami.Theme.disabledTextColor
            Accessible.role: Accessible.StaticText
            Accessible.name: text
        }

        component BarButton: BigscreenUI.RoundButton {
            Accessible.name: text
            Keys.onUpPressed: field.forceActiveFocus()
        }

        BarButton {
            id: previousButton
            icon.name: "go-up"
            text: qsTr("Previous match")
            KeyNavigation.left: field
            KeyNavigation.right: nextButton
            onClicked: bar.step(false)
        }
        BarButton {
            id: nextButton
            icon.name: "go-down"
            text: qsTr("Next match")
            KeyNavigation.left: previousButton
            KeyNavigation.right: closeButton
            onClicked: bar.step(true)
        }
        BarButton {
            id: closeButton
            icon.name: "window-close"
            text: qsTr("Close find")
            KeyNavigation.left: nextButton
            onClicked: bar.close()
        }
    }
}
