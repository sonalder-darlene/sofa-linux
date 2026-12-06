// SPDX-License-Identifier: GPL-3.0-only
//
// The pages Settings opens over itself, one at a time: Menu buttons. Each is made when it is first asked for. Back
// on a page returns to Settings, on the row that opened it.

import QtQuick

FocusScope {
    id: pages

    // The menu's buttons, for Menu buttons: [{id, icon, label}].
    property var menuButtons: []
    // The page in sight: "menu", or "" for none.
    property string current: ""

    signal back()
    signal notify(string text)

    function show(name) {
        current = name;
        const loader = name === "menu" ? menuPage : null;
        if (loader) {
            loader.active = true;
            loader.item.start();
        }
    }

    Loader {
        id: menuPage
        anchors.fill: parent
        active: false
        visible: pages.current === "menu"
        focus: visible
        sourceComponent: MenuButtonsPage {
            buttons: pages.menuButtons
            onBack: pages.back()
            onNotify: text => pages.notify(text)
        }
    }
}
