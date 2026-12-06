// SPDX-License-Identifier: GPL-3.0-only
//
// The sign of scroll mode, in the bottom right corner while it is on: the arrows scroll the page, OK or Back leave it.

import QtQuick
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI

Rectangle {
    id: sign

    property bool active: false

    visible: active
    anchors.right: parent.right
    anchors.bottom: parent.bottom
    anchors.rightMargin: Kirigami.Units.gridUnit * 5
    anchors.bottomMargin: Kirigami.Units.gridUnit * 5
    width: label.implicitWidth + Kirigami.Units.gridUnit * 2
    height: label.implicitHeight + Kirigami.Units.largeSpacing * 2
    radius: height / 2
    color: Qt.rgba(0, 0, 0, 0.8)
    Accessible.role: Accessible.StaticText
    Accessible.name: label.text

    BigscreenUI.Label {
        id: label
        anchors.centerIn: parent
        color: "white"
        text: qsTr("Scroll mode · ↑↓←→ scroll · OK or Back to exit")
        Accessible.ignored: true
    }
}
