// SPDX-License-Identifier: GPL-3.0-only
//
// The keyboard's shortcuts for the browser window: the ones a remote or a game pad can also send (Home, Back, Menu,
// Forward) and a keyboard's, as in desktop browsers. They only call what the window offers; `main` is that window.

import QtQuick

Item {
    id: shortcuts

    required property var main

    // The address shortcut was used on the start page: its search field takes the focus.
    signal startSearchRequested()

    // A keyboard's shortcuts act on a page or the start page, never over a dialog.
    readonly property bool shortcutsOn: (main.screen === "page" || main.screen === "start") && !main.dialogOpen
    // The address and tab shortcuts: not in a web app's window, which has one page and no address.
    readonly property bool browserOn: shortcutsOn && !main.appMode

    Shortcut {
        sequence: "F11"
        onActivated: main.visibility === Window.FullScreen ? main.showNormal() : main.showFullScreen()
    }
    Shortcut {
        sequences: ["HomePage", "Alt+Home"]
        onActivated: main.goHome()
    }
    // With the pointer off (or a mouse in use), the page has the keys; these still reach Sofa.
    Shortcut {
        sequences: ["Back", "Esc"]
        enabled: main.screen === "page" && !main.menuShown && !main.dialogOpen && !main.host.remoteKeys
        onActivated: main.pageBack()
    }
    Shortcut {
        sequence: "Menu"
        enabled: main.screen === "page" && !main.menuShown && !main.dialogOpen && !main.host.remoteKeys
        onActivated: main.openMenu()
    }
    Shortcut {
        sequence: "Forward"
        enabled: main.screen === "page" && !main.dialogOpen && !main.host.remoteKeys
        onActivated: main.pageForward()
    }
    Shortcut {
        sequences: [StandardKey.Refresh]
        enabled: main.screen === "page" && main.currentView !== null
        onActivated: main.currentView.reload()
    }

    // A keyboard's shortcuts, as in desktop browsers (shortcutsOn above).
    Shortcut {
        sequences: ["Ctrl+L", "F6"]
        enabled: shortcuts.browserOn
        onActivated: main.screen === "page" ? main.menuAction("address") : shortcuts.startSearchRequested()
    }
    Shortcut {
        sequence: "Ctrl+T"
        enabled: shortcuts.browserOn
        onActivated: main.newTab()
    }
    Shortcut {
        sequence: "Ctrl+W"
        enabled: shortcuts.browserOn
        onActivated: main.closeTabs([main.currentId])
    }
    Shortcut {
        sequences: ["Ctrl+Tab", "Ctrl+PgDown"]
        enabled: shortcuts.browserOn
        onActivated: main.stepTab(1)
    }
    Shortcut {
        // Shift+Tab arrives as Backtab, with or without Shift among the modifiers.
        sequences: ["Ctrl+Shift+Tab", "Ctrl+Shift+Backtab", "Ctrl+Backtab", "Ctrl+PgUp"]
        enabled: shortcuts.browserOn
        onActivated: main.stepTab(-1)
    }
    Shortcut {
        sequence: "Alt+Left"
        enabled: shortcuts.shortcutsOn && main.screen === "page"
        onActivated: main.pageHistory(false)
    }
    Shortcut {
        sequence: "Alt+Right"
        enabled: shortcuts.shortcutsOn && main.screen === "page"
        onActivated: main.pageHistory(true)
    }
    Shortcut {
        sequences: ["Ctrl++", "Ctrl+=", "Ctrl+Shift+=", "Ctrl+Num++"]
        enabled: shortcuts.shortcutsOn && main.screen === "page"
        onActivated: main.keyZoom("zoomIn")
    }
    Shortcut {
        sequences: ["Ctrl+-", "Ctrl+Num+-"]
        enabled: shortcuts.shortcutsOn && main.screen === "page"
        onActivated: main.keyZoom("zoomOut")
    }
    Shortcut {
        sequences: ["Ctrl+0", "Ctrl+Num+0"]
        enabled: shortcuts.shortcutsOn && main.screen === "page"
        onActivated: main.keyZoom("zoomReset")
    }
}
