// SPDX-License-Identifier: GPL-3.0-only
//
// The pages Settings opens over itself, one at a time: Menu buttons, Start page, Start page background, Support
// Sofa. Each is made when it is first asked for. Back on a page returns to Settings, on the row that opened it.

import QtQuick

FocusScope {
    id: pages

    // The menu's buttons, for Menu buttons: [{id, icon, label}].
    property var menuButtons: []
    // The start page's rows and buttons, for Start page: {rows: [{id, icon, label}], buttons: [{id, icon, label}]}.
    property var startThings: ({ rows: [], buttons: [] })
    // The page in sight: "menu", "home", "background", "support", or "" for none.
    property string current: ""

    signal back()
    signal notify(string text)

    function show(name) {
        current = name;
        const loader = ({ menu: menuPage, home: homePage, background: backgroundPage, support: supportPage })[name];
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

    Loader {
        id: homePage
        anchors.fill: parent
        active: false
        visible: pages.current === "home"
        focus: visible
        sourceComponent: StartLayoutPage {
            things: pages.startThings
            onBack: pages.back()
            onNotify: text => pages.notify(text)
        }
    }

    Loader {
        id: backgroundPage
        anchors.fill: parent
        active: false
        visible: pages.current === "background"
        focus: visible
        sourceComponent: BackgroundPage {
            onBack: pages.back()
            onNotify: text => pages.notify(text)
        }
    }

    Loader {
        id: supportPage
        anchors.fill: parent
        active: false
        visible: pages.current === "support"
        focus: visible
        sourceComponent: SupportPage {
            onBack: pages.back()
        }
    }
}
