// SPDX-License-Identifier: GPL-3.0-only
//
// A Settings page that puts things in order and shows or hides them (Menu buttons, Start page): a row for each, in
// one or more sections, and at the bottom a preview of the result. OK picks a row up, Up and Down carry it within
// its section and OK puts it down (Back puts it back where it was); Right reaches the row's switch, which shows or
// hides it. Every change is saved at once. A thing that can't be hidden says "Always shown" and has no switch.

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI
import Sofa

BigscreenUI.Page {
    id: editor

    // The hint line: for a row, for its switch, for the Reset button (while a row is carried it says how to carry).
    property string hint: ""
    property string hintSwitch: ""
    property string hintReset: ""
    property string resetText: ""
    property string resetConfirm: ""
    // What is drawn under the list: it reads `editor.litKind` and `editor.litId` (the row in focus or carried) and
    // `editor.shownIds(section)`.
    property Component preview: null
    property string previewTitle: ""

    // The lists, as load() got them: [{kind, title, stored, things: [{id, icon, label}], extra: {label, hint, value}}].
    // `kind` is a list Arrange knows; `things` are the ones this build has (others keep their place, unseen).
    property var sections: []
    // Per section, the rows on screen: [{id, icon, label, shown, locked, at (its place in the stored order)}].
    property var entries: []
    // The lines of the page, fixed while it is open: [{type: "row" | "extra" | "reset", section, index, header}].
    property var lines: []
    // The line being carried (-1: none), and the stored order when it was picked up.
    property int moving: -1
    property string movingFrom: ""
    // The line in focus, and whether its switch has it.
    property int focusedLine: 0
    property bool onSwitch: false

    readonly property var focusedEntry: {
        const line = lines[moving >= 0 ? moving : focusedLine];
        return line && line.type === "row" ? entries[line.section][line.index] : null;
    }
    readonly property string litId: focusedEntry ? focusedEntry.id : ""
    readonly property string litKind: {
        const line = lines[moving >= 0 ? moving : focusedLine];
        return line && line.type === "row" ? sections[line.section].kind : "";
    }

    // A section's order changed: `stored` is its new text.
    signal saved(int section, string stored)
    // OK on a section's extra row.
    signal extraPicked(int section)
    // Reset was confirmed: the page puts its settings back and calls load() again.
    signal resetRequested()
    signal back()

    background: BigscreenUI.AmbientBackground {}

    BigscreenUI.BackHandler.enabled: visible
    BigscreenUI.BackHandler.onActivated: {
        if (moving >= 0) {
            putBack();
        } else {
            back();
        }
    }

    // Shows `sections`; with `keepFocus` the line in focus stays (after a reset or an extra row's choice).
    function load(sections, keepFocus) {
        moving = -1;
        editor.sections = sections;
        entries = sections.map(read);
        const next = [];
        sections.forEach((section, s) => {
            entries[s].forEach((entry, i) => next.push({ type: "row", section: s, index: i, header: i === 0 ? section.title : "" }));
            if (section.extra) {
                next.push({ type: "extra", section: s, index: 0, header: "" });
            }
        });
        next.push({ type: "reset", section: -1, index: 0, header: "" });
        if (JSON.stringify(next) !== JSON.stringify(lines)) {
            lines = next;
        }
        if (!keepFocus) {
            onSwitch = false;
            focusLine(0);
            scroller.contentY = 0;
        }
    }

    function read(section) {
        const list = JSON.parse(Arrange.list(section.kind, section.stored)).entries;
        const out = [];
        list.forEach((entry, at) => {
            const thing = section.things.find(t => t.id === entry.id);
            if (thing) {
                out.push({ id: entry.id, icon: thing.icon, label: thing.label, shown: entry.shown, locked: entry.locked, at: at });
            }
        });
        return out;
    }

    // The ids section `s` shows, in order.
    function shownIds(s) {
        return (entries[s] || []).filter(e => e.shown).map(e => e.id);
    }

    function setStored(s, stored) {
        sections[s].stored = stored;
        const all = entries.slice();
        all[s] = read(sections[s]);
        entries = all;
    }

    function focusLine(i) {
        const item = rows.itemAt(i);
        if (item) {
            focusedLine = i;
            item.takeFocus();
        }
    }

    // Up or Down from a line: the next line, or while carrying, the carried row one place further in its section.
    function step(by) {
        if (moving < 0) {
            if (focusedLine + by >= 0 && focusedLine + by < lines.length) {
                focusLine(focusedLine + by);
            }
            return;
        }
        const line = lines[moving];
        const list = entries[line.section];
        const to = line.index + by;
        if (to < 0 || to >= list.length) {
            return;
        }
        const section = sections[line.section];
        setStored(line.section, Arrange.moved(section.kind, section.stored, list[line.index].at, list[to].at));
        moving += by;
        focusLine(moving);
    }

    function pickUp(i) {
        movingFrom = sections[lines[i].section].stored;
        moving = i;
    }

    function putDown() {
        const s = lines[moving].section;
        moving = -1;
        if (sections[s].stored !== movingFrom) {
            saved(s, sections[s].stored);
        }
    }

    function putBack() {
        const line = lines[moving];
        const id = entries[line.section][line.index].id;
        setStored(line.section, movingFrom);
        const first = moving - line.index;
        moving = -1;
        focusLine(first + entries[line.section].findIndex(e => e.id === id));
    }

    function toggle(i) {
        const line = lines[i];
        const entry = entries[line.section][line.index];
        const section = sections[line.section];
        setStored(line.section, Arrange.shown(section.kind, section.stored, entry.at, !entry.shown));
        saved(line.section, sections[line.section].stored);
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: Kirigami.Units.largeSpacing

        BigscreenUI.Label {
            Layout.alignment: Qt.AlignHCenter
            Layout.topMargin: Kirigami.Units.largeSpacing
            Layout.preferredWidth: scroller.listWidth
            text: {
                const line = editor.lines[editor.focusedLine];
                return editor.moving >= 0 ? qsTr("▲ ▼ move it. OK puts it here. Back puts it back where it was.")
                     : !line ? ""
                     : line.type === "reset" ? editor.hintReset
                     : line.type === "extra" ? editor.sections[line.section].extra.hint
                     : editor.onSwitch ? editor.hintSwitch : editor.hint;
            }
            wrapMode: Text.Wrap
            color: Kirigami.Theme.disabledTextColor
        }

        Flickable {
            id: scroller
            readonly property real listWidth: Math.min(editor.width - editor.contentMargins.left - editor.contentMargins.right,
                                                       Kirigami.Units.gridUnit * 44)
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentHeight: column.height + Kirigami.Units.gridUnit
            clip: true
            boundsBehavior: Flickable.StopAtBounds

            function reveal(item) {
                const top = item.y - Kirigami.Units.gridUnit * 3;
                const bottom = item.y + item.height + Kirigami.Units.gridUnit * 3;
                if (top < contentY) {
                    contentY = Math.max(0, top);
                } else if (bottom > contentY + height) {
                    contentY = Math.max(0, Math.min(contentHeight - height, bottom - height));
                }
            }

            Behavior on contentY {
                NumberAnimation { duration: Kirigami.Units.shortDuration }
            }

            Column {
                id: column
                x: (scroller.width - width) / 2
                width: scroller.listWidth
                spacing: Kirigami.Units.smallSpacing

                Repeater {
                    id: rows
                    model: editor.lines

                    delegate: ColumnLayout {
                        id: line
                        required property var modelData
                        required property int index
                        readonly property bool isRow: modelData.type === "row"
                        // What this place shows now: a carried row changes places, the lines stay.
                        readonly property var entry: isRow ? editor.entries[modelData.section][modelData.index] : null
                        readonly property bool carried: editor.moving === index
                        readonly property bool hasSwitch: isRow && entry !== null && !entry.locked
                        readonly property string stateText: !isRow || entry === null ? "" : entry.locked ? qsTr("Always shown")
                                                            : entry.shown ? qsTr("Shown") : qsTr("Hidden")

                        function takeFocus() {
                            (editor.onSwitch && hasSwitch ? flip : main).forceActiveFocus();
                        }

                        width: column.width
                        spacing: 0
                        opacity: editor.moving >= 0 && !carried ? 0.45 : 1
                        z: carried ? 1 : 0

                        BigscreenUI.Label {
                            Layout.fillWidth: true
                            Layout.topMargin: Kirigami.Units.gridUnit
                            Layout.bottomMargin: Kirigami.Units.smallSpacing
                            Layout.leftMargin: Kirigami.Units.largeSpacing
                            visible: line.modelData.header !== ""
                            text: line.modelData.header
                            type: BigscreenUI.Label.Section
                            Accessible.role: Accessible.Heading
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            Layout.topMargin: line.modelData.type === "row" ? 0 : Kirigami.Units.largeSpacing
                            spacing: Kirigami.Units.smallSpacing

                            BigscreenUI.ButtonDelegate {
                                id: main
                                Layout.fillWidth: true
                                icon.name: line.entry ? line.entry.icon : line.modelData.type === "reset" ? "edit-reset" : ""
                                text: line.entry ? line.entry.label
                                    : line.modelData.type === "extra" ? editor.sections[line.modelData.section].extra.label
                                    : editor.resetText
                                // A hidden one keeps its place, greyed.
                                textItem.opacity: line.entry && !line.entry.shown ? 0.45 : 1
                                Accessible.name: !line.entry ? text
                                    : line.carried ? qsTr("%1, moving, %2 of %3").arg(text).arg(line.modelData.index + 1)
                                                                                 .arg(editor.entries[line.modelData.section].length)
                                    : qsTr("%1, %2, %3 of %4").arg(text).arg(line.stateText).arg(line.modelData.index + 1)
                                                              .arg(editor.entries[line.modelData.section].length)
                                Accessible.description: line.isRow && editor.moving < 0
                                    ? qsTr("OK picks it up, then up and down move it and OK puts it down. Right goes to the switch that shows or hides it.")
                                    : ""
                                trailing: RowLayout {
                                    spacing: Kirigami.Units.largeSpacing
                                    BigscreenUI.Label {
                                        id: stateLabel
                                        visible: line.modelData.type !== "reset" && (!line.isRow || !line.hasSwitch)
                                        text: line.modelData.type === "extra" ? editor.sections[line.modelData.section].extra.value
                                            : line.stateText
                                        color: Kirigami.Theme.disabledTextColor
                                        Accessible.ignored: true
                                    }
                                    Kirigami.Icon {
                                        visible: line.carried
                                        source: "transform-move-vertical"
                                        color: Kirigami.Theme.highlightColor
                                        implicitWidth: Kirigami.Units.iconSizes.smallMedium
                                        implicitHeight: Kirigami.Units.iconSizes.smallMedium
                                    }
                                }
                                onActiveFocusChanged: if (activeFocus) {
                                    editor.focusedLine = line.index;
                                    editor.onSwitch = false;
                                    scroller.reveal(line);
                                }
                                onClicked: {
                                    if (line.modelData.type === "reset") {
                                        confirm.ask(editor.resetText, editor.resetConfirm,
                                                    [{ text: qsTr("Reset"), value: true }, { text: qsTr("Cancel"), value: false }],
                                                    yes => { if (yes) editor.resetRequested(); }, 1);
                                    } else if (line.modelData.type === "extra") {
                                        editor.extraPicked(line.modelData.section);
                                    } else if (line.carried) {
                                        editor.putDown();
                                    } else if (editor.moving < 0) {
                                        editor.pickUp(line.index);
                                    }
                                }
                                Keys.onUpPressed: editor.step(-1)
                                Keys.onDownPressed: editor.step(1)
                                // Page Up and Page Down (a remote's Channel keys) carry too.
                                Keys.onPressed: event => {
                                    if (editor.moving >= 0 && (event.key === Qt.Key_PageUp || event.key === Qt.Key_PageDown)) {
                                        event.accepted = true;
                                        editor.step(event.key === Qt.Key_PageUp ? -1 : 1);
                                    }
                                }
                                Keys.onLeftPressed: {}
                                // Stays on a row without a switch, and on a carried one.
                                Keys.onRightPressed: if (line.hasSwitch && editor.moving < 0) flip.forceActiveFocus()

                                // The carried row is outlined.
                                Rectangle {
                                    anchors.fill: parent
                                    anchors.margins: main.topInset
                                    visible: line.carried
                                    color: "transparent"
                                    radius: Kirigami.Units.cornerRadius
                                    border.width: 3
                                    border.color: Kirigami.Theme.highlightColor
                                }
                            }

                            BigscreenUI.ButtonDelegate {
                                id: flip
                                visible: line.hasSwitch
                                Layout.fillWidth: false
                                Layout.preferredWidth: Kirigami.Units.gridUnit * 11
                                text: line.entry && line.entry.shown ? qsTr("Shown") : qsTr("Hidden")
                                Accessible.role: Accessible.CheckBox
                                Accessible.name: line.entry ? line.entry.label : ""
                                Accessible.checkable: true
                                Accessible.checked: line.entry !== null && line.entry.shown
                                trailing: BigscreenUI.SwitchIndicator {
                                    checked: line.entry !== null && line.entry.shown
                                    highlighted: flip.activeFocus || flip.hovered
                                }
                                onActiveFocusChanged: if (activeFocus) {
                                    editor.focusedLine = line.index;
                                    editor.onSwitch = true;
                                    scroller.reveal(line);
                                }
                                onClicked: if (editor.moving < 0) editor.toggle(line.index)
                                Keys.onUpPressed: editor.step(-1)
                                Keys.onDownPressed: editor.step(1)
                                Keys.onLeftPressed: main.forceActiveFocus()
                                Keys.onRightPressed: {}
                            }
                        }
                    }
                }
            }
        }

        // The result, as it will look.
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: previewColumn.implicitHeight + Kirigami.Units.gridUnit * 2
            visible: editor.preview !== null
            color: Qt.alpha(Kirigami.Theme.backgroundColor, 0.6)

            ColumnLayout {
                id: previewColumn
                anchors.fill: parent
                anchors.leftMargin: editor.contentMargins.left
                anchors.rightMargin: editor.contentMargins.right
                anchors.topMargin: Kirigami.Units.gridUnit
                anchors.bottomMargin: Kirigami.Units.gridUnit
                spacing: Kirigami.Units.largeSpacing

                BigscreenUI.Label {
                    text: editor.previewTitle
                    type: BigscreenUI.Label.Small
                    color: Kirigami.Theme.disabledTextColor
                    Accessible.ignored: true
                }
                Loader {
                    Layout.fillWidth: true
                    sourceComponent: editor.preview
                    Accessible.ignored: true
                }
            }
        }
    }

    ChoiceDialog {
        id: confirm
        onClosed: if (editor.visible) editor.focusLine(editor.focusedLine)
    }
}
