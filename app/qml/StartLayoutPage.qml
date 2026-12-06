// SPDX-License-Identifier: GPL-3.0-only
//
// Settings → Start page: the start page's rows and the buttons at its top in the user's order, each shown or hidden
// (Settings always shown), and how many lines of bookmarks it shows, kept in the `home_layout` setting. Whether Most
// visited shows is its own setting (`most_visited`); its switch here flips that one. Under the list, the start page
// drawn small.

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI
import Sofa
import "words.js" as Words

ArrangeEditor {
    id: page

    // What the start page has: {rows: [{id, icon, label}], buttons: [{id, icon, label}]}.
    property var things: ({ rows: [], buttons: [] })
    // The layout as stored now (Arrange.home).
    property var home: ({ rows: "", buttons: "", bookmarkRows: 1, maxBookmarkRows: 4, perRow: 12 })

    signal notify(string text)

    title: qsTr("Start page")
    hint: qsTr("OK picks a row or button up to move it. ▶ shows or hides it.")
    hintSwitch: qsTr("OK shows or hides it on the start page.")
    hintReset: qsTr("Every row and button back in its first place, all of them shown, and one row of bookmarks.")
    resetText: qsTr("Reset to the default start page")
    resetConfirm: qsTr("Put every row and button back in its first place, show them all, and show one row of bookmarks?")
    previewTitle: qsTr("Your start page")

    function linesLabel(n) {
        return Words.count(n, qsTr("%n row, up to %1 bookmarks"), qsTr("%n rows, up to %1 bookmarks")).arg(n * home.perRow);
    }

    function start() {
        reload(false);
    }

    function reload(keepFocus) {
        home = JSON.parse(Arrange.home(Session.value("home_layout"), Session.value("most_visited") === "true"));
        load([
            {
                kind: "rows", title: qsTr("Rows"), stored: home.rows, things: things.rows,
                extra: {
                    label: qsTr("Bookmarks rows"),
                    hint: qsTr("OK chooses how many rows of bookmarks the start page shows, %1 to a row.").arg(home.perRow),
                    value: linesLabel(home.bookmarkRows)
                }
            },
            { kind: "buttons", title: qsTr("Buttons at the top"), stored: home.buttons, things: things.buttons }
        ], keepFocus);
    }

    function keep(rows, buttons, lines) {
        const mostVisited = JSON.parse(Arrange.list("rows", rows)).entries.some(e => e.id === "most_visited" && e.shown);
        Session.setValue("most_visited", mostVisited ? "true" : "false");
        Session.setValue("home_layout", Arrange.homeOf(rows, buttons, lines));
        home = JSON.parse(Arrange.home(Session.value("home_layout"), mostVisited));
    }

    onSaved: (section, stored) => keep(section === 0 ? stored : home.rows, section === 1 ? stored : home.buttons, home.bookmarkRows)
    onExtraPicked: {
        const options = [];
        for (let n = 1; n <= home.maxBookmarkRows; n++) {
            options.push({ text: linesLabel(n), value: n });
        }
        linesDialog.ask(qsTr("Bookmarks rows"), "", options, n => {
            keep(home.rows, home.buttons, n);
            reload(true);
        }, home.bookmarkRows - 1);
    }
    onResetRequested: {
        Session.setValue("most_visited", "true");
        Session.setValue("home_layout", "");
        reload(true);
        notify(qsTr("Start page reset"));
    }

    // The start page as bars and dots: the search button and the round buttons at the top, then a bar of cards for
    // each row, the one in focus lit.
    preview: ColumnLayout {
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.largeSpacing

            Rectangle {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 14
                Layout.preferredHeight: Kirigami.Units.gridUnit
                radius: height / 2
                color: Qt.alpha(Kirigami.Theme.textColor, 0.15)
            }
            Repeater {
                model: page.shownIds(1)

                delegate: Rectangle {
                    id: dot
                    required property string modelData
                    readonly property bool lit: page.litKind === "buttons" && page.litId === modelData
                    readonly property var thing: page.things.buttons.find(b => b.id === modelData)
                    Layout.preferredWidth: Kirigami.Units.iconSizes.medium
                    Layout.preferredHeight: width
                    radius: width / 2
                    color: lit ? Kirigami.Theme.highlightColor : "transparent"

                    Kirigami.Icon {
                        anchors.centerIn: parent
                        width: Kirigami.Units.iconSizes.small
                        height: width
                        source: dot.thing ? dot.thing.icon : ""
                        color: dot.lit ? Kirigami.Theme.highlightedTextColor : Kirigami.Theme.textColor
                    }
                }
            }
            Item {
                Layout.fillWidth: true
            }
        }

        // Room for every line there can be, so the list above keeps its height whatever is shown.
        Column {
            Layout.fillWidth: true
            Layout.preferredHeight: (page.home.maxBookmarkRows + 2) * Kirigami.Units.gridUnit
            spacing: 0

            Repeater {
                // One line for each row, and one more for each further line of bookmarks.
                model: {
                    const out = [];
                    for (const id of page.shownIds(0)) {
                        const thing = page.things.rows.find(r => r.id === id);
                        const count = id === "bookmarks" ? page.home.bookmarkRows : 1;
                        for (let i = 0; i < count; i++) {
                            out.push({ id: id, label: i === 0 && thing ? thing.label : "" });
                        }
                    }
                    return out;
                }

                delegate: RowLayout {
                    id: bar
                    required property var modelData
                    readonly property bool lit: page.litKind === "rows" && page.litId === modelData.id
                    height: Kirigami.Units.gridUnit
                    spacing: Kirigami.Units.largeSpacing

                    BigscreenUI.Label {
                        Layout.preferredWidth: Kirigami.Units.gridUnit * 9
                        text: bar.modelData.label
                        type: BigscreenUI.Label.Small
                        color: bar.lit ? Kirigami.Theme.textColor : Kirigami.Theme.disabledTextColor
                        elide: Text.ElideRight
                    }
                    Repeater {
                        model: 8

                        delegate: Rectangle {
                            Layout.preferredWidth: Kirigami.Units.gridUnit * 4
                            Layout.preferredHeight: Kirigami.Units.gridUnit * 0.6
                            radius: 3
                            color: bar.lit ? Kirigami.Theme.highlightColor : Qt.alpha(Kirigami.Theme.textColor, 0.15)
                        }
                    }
                }
            }
        }
    }

    ChoiceDialog {
        id: linesDialog
        onClosed: if (page.visible) page.focusLine(page.focusedLine)
    }
}
