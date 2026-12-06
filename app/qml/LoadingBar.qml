// SPDX-License-Identifier: GPL-3.0-only
//
// A thin bar along the top of the page while it loads, filling as the page comes in; gone once it has loaded (or the
// load was stopped). It follows the page in sight.

import QtQuick
import org.kde.kirigami as Kirigami

Rectangle {
    id: bar

    // The page in sight, or null.
    property var view: null
    readonly property bool loading: view !== null && view.loading

    anchors.top: parent.top
    anchors.left: parent.left
    height: Math.max(3, Math.round(Kirigami.Units.smallSpacing * 1.5))
    color: Kirigami.Theme.highlightColor
    visible: loading
    width: loading ? parent.width * Math.max(0, Math.min(100, view.loadProgress)) / 100 : 0
    Accessible.ignored: true

    // Grows smoothly between the engine's steps; starts from nothing on the next page.
    Behavior on width {
        enabled: bar.loading
        NumberAnimation { duration: 150 }
    }
}
