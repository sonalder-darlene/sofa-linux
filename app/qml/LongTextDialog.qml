// SPDX-License-Identifier: GPL-3.0-only
//
// A long text to read (the licence, the third-party notices), on KDE's TV dialog: Up and Down scroll it, Page Up and
// Page Down a screen at a time, OK or Back closes it.

import QtQuick
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI

BigscreenUI.Dialog {
    id: dialog

    property string text: ""

    // Shows `text` under `title`, from its first line.
    function show(title, text) {
        dialog.title = title;
        dialog.text = text;
        open();
    }

    // Nothing to choose: no row of buttons.
    footer: null
    openFocusItem: view
    width: parent ? Math.min(parent.width * 0.8, Kirigami.Units.gridUnit * 60) : implicitWidth
    onAboutToShow: view.contentY = 0

    contentItem: Flickable {
        id: view

        // How far one press of Up or Down goes: a few lines.
        readonly property real step: Kirigami.Units.gridUnit * 4

        function scrollBy(distance) {
            contentY = Math.max(0, Math.min(Math.max(0, contentHeight - height), contentY + distance));
        }

        implicitHeight: Math.min(contentHeight, dialog.parent ? dialog.parent.height * 0.65 : Kirigami.Units.gridUnit * 20)
        contentWidth: width
        contentHeight: label.implicitHeight
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        Accessible.role: Accessible.StaticText
        Accessible.name: dialog.text

        Keys.onUpPressed: scrollBy(-step)
        Keys.onDownPressed: scrollBy(step)
        Keys.onPressed: event => {
            if (event.key === Qt.Key_PageUp || event.key === Qt.Key_ChannelUp) {
                scrollBy(-height * 0.9);
            } else if (event.key === Qt.Key_PageDown || event.key === Qt.Key_ChannelDown) {
                scrollBy(height * 0.9);
            } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Select) {
                dialog.close();
            } else {
                return;
            }
            event.accepted = true;
        }

        Behavior on contentY {
            NumberAnimation {
                duration: Kirigami.Units.shortDuration
            }
        }

        BigscreenUI.Label {
            id: label
            width: view.width
            text: dialog.text
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            type: BigscreenUI.Label.Small
        }
    }
}
