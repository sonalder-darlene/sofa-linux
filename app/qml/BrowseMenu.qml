// SPDX-License-Identifier: GPL-3.0-only
//
// Sofa's menu over a page (Back or Menu on the remote), laid out as KDE's TV apps lay out their controls over what
// plays: at the bottom, over a dark veil. On top the page's address, the tabs (when there are two or more) and "New
// tab"; under it a row of round buttons, the name of the one in focus under the row. It opens on the button used last
// (Home the first time); Back closes it. OK on another tab switches to it; OK on the tab in sight, or OK held on any
// tab, asks which tabs to close. A button that can't be used now (Back with no page behind) stays in its place,
// greyed, so the focus never jumps.

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI
import Sofa

FocusScope {
    id: menu

    // [{id, name, current}]
    property var tabs: []
    property string address: ""
    property bool canGoBack: false
    property bool canGoForward: false
    property bool bookmarked: false
    property bool pointerOn: true
    property bool privateMode: false
    // In a web app's window: no address, tabs or browser screens; Home closes the app.
    property bool appMode: false
    // The page in sight is a web page, and ad blocking is on for its site.
    property bool webPage: false
    property bool adBlockOn: true
    // What ad blocking stopped on the page in sight since it started.
    property int blocked: 0
    // A pop-up or redirect was just blocked: "Allow once" shows.
    property bool allowPending: false
    property real zoom: 1
    // The page in sight is loading: Reload becomes Stop.
    property bool loading: false

    signal action(string name)
    signal tabChosen(int id)
    signal tabHeld(int id)
    signal closeRequested()

    property string lastFocused: "home"
    // How far up the panel reaches, for notices shown over it.
    readonly property real panelHeight: panel.height + panel.anchors.bottomMargin

    function show() {
        const all = buttonRow.buttons();
        const b = all.find(c => c.objectName === lastFocused && c.available)
               || all.find(c => c.available);
        if (b) {
            b.forceActiveFocus();
        }
    }

    // The buttons the user can arrange (Settings → Menu buttons), by the id each is stored under: [{id, icon, label}].
    function slots() {
        const out = [];
        for (const button of buttonRow.declared) {
            if (button.slot !== "" && !out.some(s => s.id === button.slot)) {
                out.push({ id: button.slot, icon: button.slotIcon, label: button.slotLabel });
            }
        }
        return out;
    }

    // Puts the buttons in the user's order and takes the hidden ones away. A button the order doesn't name stays
    // after the one it follows (first, when that one is hidden), or after the one written before it.
    function arrange() {
        const entries = JSON.parse(Arrange.list("menu", Session.value("menu_buttons"))).entries;
        const ordered = [];
        for (const entry of entries) {
            for (const button of buttonRow.declared.filter(b => b.slot === entry.id)) {
                button.shownByUser = entry.shown;
                ordered.push(button);
            }
        }
        buttonRow.declared.forEach((button, i) => {
            if (ordered.includes(button)) {
                return;
            }
            let after = -1;
            if (button.follows !== "") {
                for (let k = ordered.length - 1; k >= 0 && after < 0; k--) {
                    if (ordered[k].slot === button.follows && ordered[k].shownByUser) {
                        after = k;
                    }
                }
            } else if (i > 0) {
                after = ordered.indexOf(buttonRow.declared[i - 1]);
            }
            ordered.splice(after + 1, 0, button);
        });
        const now = [];
        for (let i = 0; i < buttonRow.children.length; i++) {
            if (buttonRow.children[i].objectName !== "") {
                now.push(buttonRow.children[i]);
            }
        }
        if (now.length === ordered.length && now.every((button, i) => button === ordered[i])) {
            return;
        }
        // A row lays its buttons out in the order they joined it.
        ordered.forEach(button => button.parent = resting);
        ordered.forEach(button => button.parent = buttonRow);
    }

    onVisibleChanged: if (visible) arrange()

    Item {
        id: resting
        visible: false
    }

    BigscreenUI.BackHandler.enabled: visible
    BigscreenUI.BackHandler.onActivated: menu.closeRequested()
    Keys.onMenuPressed: menu.closeRequested()

    // Pressing outside the panel closes the menu (a mouse or a touch screen).
    TapHandler {
        onTapped: menu.closeRequested()
    }

    Rectangle {
        anchors.fill: parent
        gradient: Gradient {
            GradientStop { position: 0.0; color: Qt.rgba(0, 0, 0, 0.35) }
            GradientStop { position: 0.45; color: Qt.rgba(0, 0, 0, 0.75) }
            GradientStop { position: 1.0; color: Qt.rgba(0, 0, 0, 0.95) }
        }
    }

    ColumnLayout {
        id: panel
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.leftMargin: BigscreenUI.Units.horizontalScreenMarginFor(menu.width)
        anchors.rightMargin: BigscreenUI.Units.horizontalScreenMarginFor(menu.width)
        anchors.bottomMargin: BigscreenUI.Units.verticalScreenMarginFor(menu.height)
        spacing: Kirigami.Units.gridUnit
        // Light text and controls over the dark veil, whatever the colour scheme.
        Kirigami.Theme.colorSet: Kirigami.Theme.Complementary
        Kirigami.Theme.inherit: false

        // Taps on the panel itself don't close the menu.
        TapHandler {}

        RowLayout {
            id: strip
            Layout.fillWidth: true
            visible: !menu.appMode
            spacing: Kirigami.Units.largeSpacing

            BigscreenUI.Button {
                id: addressButton
                Layout.preferredWidth: menu.tabs.length > 1 ? Kirigami.Units.gridUnit * 18 : Kirigami.Units.gridUnit * 34
                Layout.maximumWidth: strip.width - newTabChip.width - strip.spacing
                icon.name: menu.privateMode ? "view-private" : "search"
                text: menu.address
                Accessible.name: qsTr("Address: %1").arg(menu.address)
                Keys.onDownPressed: menu.show()
                Keys.onRightPressed: chips.count > 0 ? chips.focusAt(0) : newTabChip.forceActiveFocus()
                onClicked: menu.action("address")
            }

            ListView {
                id: chips
                Layout.fillWidth: true
                Layout.preferredHeight: newTabChip.implicitHeight
                orientation: ListView.Horizontal
                spacing: Kirigami.Units.largeSpacing
                clip: true
                visible: menu.tabs.length > 1
                model: menu.tabs.length > 1 ? menu.tabs : []
                keyNavigationEnabled: true
                boundsBehavior: Flickable.StopAtBounds
                highlightRangeMode: ListView.ApplyRange
                preferredHighlightBegin: Kirigami.Units.gridUnit
                preferredHighlightEnd: width - Kirigami.Units.gridUnit
                Accessible.role: Accessible.PageTabList
                Accessible.name: qsTr("Tabs")

                function focusAt(i) {
                    currentIndex = i;
                    positionViewAtIndex(i, ListView.Contain);
                    forceActiveFocus();
                }

                Keys.onLeftPressed: currentIndex > 0 ? decrementCurrentIndex() : addressButton.forceActiveFocus()
                Keys.onRightPressed: currentIndex < count - 1 ? incrementCurrentIndex() : newTabChip.forceActiveFocus()
                Keys.onDownPressed: menu.show()

                delegate: BigscreenUI.Chip {
                    id: chip
                    required property var modelData
                    required property int index
                    width: Math.min(Kirigami.Units.gridUnit * 12, implicitWidth)
                    focus: ListView.isCurrentItem
                    // The tab in sight is marked.
                    checked: modelData.current
                    text: modelData.name
                    Accessible.role: Accessible.PageTab
                    Accessible.name: modelData.current ? qsTr("%1, in sight").arg(modelData.name) : modelData.name
                    onClicked: modelData.current ? menu.tabHeld(modelData.id) : menu.tabChosen(modelData.id)
                    onPressAndHold: menu.tabHeld(modelData.id)
                    Keys.onMenuPressed: menu.tabHeld(modelData.id)

                    contentItem: BigscreenUI.Label {
                        text: chip.text
                        horizontalAlignment: Text.AlignHCenter
                        // Two pages of one site differ at the end of their address: the middle goes.
                        elide: Text.ElideMiddle
                        Accessible.ignored: true
                    }
                }
            }

            Item {
                visible: menu.tabs.length <= 1
                Layout.fillWidth: true
            }

            BigscreenUI.Button {
                id: newTabChip
                icon.name: "tab-new"
                text: qsTr("New tab")
                Keys.onDownPressed: menu.show()
                Keys.onLeftPressed: chips.count > 0 ? chips.focusAt(chips.count - 1) : addressButton.forceActiveFocus()
                onClicked: menu.action("newTab")
            }
        }

        // The buttons scroll sideways when they don't all fit, keeping the one in focus in sight.
        Flickable {
            id: buttonScroller
            Layout.fillWidth: true
            Layout.preferredHeight: buttonRow.height
            contentWidth: buttonRow.width
            contentHeight: buttonRow.height
            interactive: contentWidth > width
            boundsBehavior: Flickable.StopAtBounds
            // Room for the focused button's outline.
            leftMargin: Kirigami.Units.smallSpacing
            rightMargin: Kirigami.Units.smallSpacing

            function reveal(item) {
                const left = item.x - Kirigami.Units.gridUnit;
                const right = item.x + item.width + Kirigami.Units.gridUnit;
                if (left < contentX) {
                    contentX = Math.max(-leftMargin, left);
                } else if (right > contentX + width) {
                    contentX = Math.min(contentWidth + rightMargin - width, right - width);
                }
            }

            Row {
                id: buttonRow
                x: Math.max(0, (buttonScroller.width - width) / 2)
                spacing: Kirigami.Units.largeSpacing * 2

                // Every button, in the order written below.
                property var declared: []
                Component.onCompleted: {
                    const all = [];
                    for (let i = 0; i < children.length; i++) {
                        if (children[i].objectName !== "") {
                            all.push(children[i]);
                        }
                    }
                    declared = all;
                }

                function buttons() {
                    const out = [];
                    for (let i = 0; i < children.length; i++) {
                        if (children[i].objectName !== "" && children[i].visible) {
                            out.push(children[i]);
                        }
                    }
                    return out;
                }

                Keys.onUpPressed: addressButton.forceActiveFocus()
                Keys.onLeftPressed: step(-1)
                Keys.onRightPressed: step(1)
                function step(delta) {
                    const list = buttons();
                    const i = list.findIndex(c => c.activeFocus);
                    if (i + delta >= 0 && i + delta < list.length) {
                        list[i + delta].forceActiveFocus();
                    }
                }

                component MenuButton: BigscreenUI.RoundButton {
                    // Greyed out and skipped by OK, but it can still take focus, so focus never jumps.
                    property bool available: true
                    // The id this button is arranged under in Settings → Menu buttons ("" for one that can't be
                    // arranged); several buttons with one id move together.
                    property string slot: objectName
                    // For a button that can't be arranged: the id it comes right after.
                    property string follows: ""
                    // False for a button hidden in Settings → Menu buttons.
                    // How Settings → Menu buttons names and draws it (a name that doesn't change with the page).
                    property string slotLabel: text
                    property string slotIcon: icon.name
                    property bool shownByUser: true
                    // False for a button a web app's window doesn't have.
                    property bool inApp: true
                    visible: shownByUser && (inApp || !menu.appMode)
                    opacity: available ? 1 : 0.4
                    Accessible.name: text
                    // What the grey shows, said to a screen reader.
                    Accessible.description: available ? "" : qsTr("Not available here")
                    onActiveFocusChanged: if (activeFocus) {
                        menu.lastFocused = objectName;
                        buttonScroller.reveal(this);
                    }
                    onClicked: if (available) menu.action(objectName)
                }

                MenuButton {
                    objectName: "home"
                    icon.name: menu.appMode ? "window-close" : "go-home"
                    //: A menu button: the start page
                    text: menu.appMode ? qsTr("Close app") : qsTr("Home")
                    slotLabel: qsTr("Home")
                    slotIcon: "go-home"
                }
                MenuButton { objectName: "watch"; icon.name: "media-playback-start"; text: qsTr("Watch", "menu button: the video on this page in full screen"); available: menu.webPage }
                MenuButton { objectName: "playIn"; slot: "play_in"; icon.name: "applications-multimedia"; text: qsTr("Play in…"); available: menu.webPage }
                MenuButton { objectName: "back"; icon.name: "go-previous"; text: qsTr("Back", "menu button: the page before this one"); available: menu.canGoBack }
                MenuButton { objectName: "forward"; icon.name: "go-next"; text: qsTr("Forward", "menu button: the page after this one"); available: menu.canGoForward }
                MenuButton {
                    objectName: "reload"
                    slotLabel: qsTr("Reload")
                    slotIcon: "view-refresh"
                    icon.name: menu.loading ? "process-stop" : "view-refresh"
                    text: menu.loading ? qsTr("Stop") : qsTr("Reload")
                }
                MenuButton { objectName: "find"; icon.name: "edit-find"; text: qsTr("Find in page"); available: menu.webPage }
                MenuButton {
                    objectName: "bookmark"
                    inApp: false
                    //: A menu button: to bookmark this page (a verb)
                    slotLabel: qsTr("Bookmark")
                    slotIcon: "non-starred-symbolic"
                    icon.name: menu.bookmarked ? "starred-symbolic" : "non-starred-symbolic"
                    text: menu.bookmarked ? qsTr("Bookmarked") : qsTr("Bookmark")
                    checked: menu.bookmarked
                }
                MenuButton { objectName: "pin"; inApp: false; icon.name: "list-add"; text: qsTr("Add to start page") }
                MenuButton {
                    objectName: "app"
                    inApp: false
                    icon.name: "applications-other"
                    text: qsTr("Add as app")
                    available: menu.webPage && !menu.privateMode
                }
                MenuButton { objectName: "bookmarks"; inApp: false; icon.name: "bookmarks"; text: qsTr("Bookmarks") }
                MenuButton { objectName: "history"; inApp: false; icon.name: "view-history"; text: qsTr("History") }
                MenuButton { objectName: "downloads"; icon.name: "folder-download"; text: qsTr("Downloads") }
                MenuButton {
                    objectName: "adblock"
                    slotLabel: qsTr("Ad block")
                    slotIcon: "security-high"
                    icon.name: menu.adBlockOn ? "security-high" : "security-low"
                    text: !menu.adBlockOn ? qsTr("Ad blocking: off for this site")
                          : menu.blocked > 0 ? qsTr("Ad blocking: on for this site · %1 blocked").arg(menu.blocked)
                          : qsTr("Ad blocking: on for this site")
                    checked: menu.adBlockOn
                    available: menu.webPage
                }
                MenuButton {
                    objectName: "allowOnce"
                    slot: ""
                    follows: "adblock"
                    icon.name: "window-new"
                    text: qsTr("Allow once: open the pop-up or redirect just blocked")
                    visible: menu.allowPending
                }
                MenuButton { objectName: "scroll"; icon.name: "transform-browse"; text: qsTr("Scroll mode"); available: menu.webPage }
                MenuButton {
                    objectName: "pointer"
                    //: The on-screen mouse pointer the arrows move
                    slotLabel: qsTr("Pointer")
                    slotIcon: "input-mouse"
                    icon.name: menu.pointerOn ? "input-mouse" : "input-keyboard"
                    text: menu.pointerOn ? qsTr("Pointer: on here") : qsTr("D-pad keys: on here")
                    available: menu.webPage
                    checked: menu.pointerOn
                }
                MenuButton {
                    objectName: "zoomOut"
                    slot: "zoom"
                    slotLabel: qsTr("Zoom")
                    slotIcon: "zoom-in"
                    icon.name: "zoom-out"
                    //: A menu button: the page shown smaller (zoom)
                    text: qsTr("Smaller")
                }
                MenuButton {
                    objectName: "zoomReset"
                    slot: "zoom"
                    icon.name: "zoom-original"
                    text: qsTr("Zoom %1 %: press to reset").arg(Math.round(menu.zoom * 100))
                }
                MenuButton { objectName: "zoomIn"; slot: "zoom"; icon.name: "zoom-in"; text: qsTr("Larger", "menu button: zoom in") }
                MenuButton { objectName: "settings"; inApp: false; icon.name: "settings-configure"; text: qsTr("Settings") }
            }
        }

        // The name of the round button in focus, as KDE's TV apps show it.
        BigscreenUI.Label {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            text: {
                const item = menu.Window.activeFocusItem;
                return item instanceof BigscreenUI.RoundButton && item.parent === buttonRow ? item.text : "";
            }
            // Keeps its height when empty, so nothing moves.
            opacity: text.length > 0 ? 1 : 0
            color: Kirigami.Theme.disabledTextColor
            Accessible.ignored: true
        }
    }
}
