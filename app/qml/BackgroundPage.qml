// SPDX-License-Identifier: GPL-3.0-only
//
// Settings → Start page background: the theme's background, the built-in colours and gradients and the user's own
// picture as swatches (OK picks one), with the start page as it will look beside them; below, Choose a picture,
// Remove picture and Dim. Every choice is saved at once and keeps the focus. The line at the top names what is in
// focus.

import QtQuick
import QtQuick.Dialogs
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI
import Sofa

BigscreenUI.Page {
    id: page

    // Bumped to read the settings again.
    property int revision: 0
    readonly property bool dark: Kirigami.Theme.backgroundColor.hslLightness < 0.5
    readonly property var looks: JSON.parse(Backdrop.looks(dark))
    readonly property var current: (revision, Backdrop.revision,
        JSON.parse(Backdrop.read(Session.value("home_background"), Session.value("home_dim"), dark)))
    // The revisions are handed in as arguments: named in a comma expression they would not count as dependencies.
    readonly property bool hasPicture: pictureKept(revision, Backdrop.revision)
    function pictureKept(revision, pictureRevision) {
        return Backdrop.pictureUrl() !== "";
    }
    // The swatches, line by line: [{stored, name, colors, kind}].
    readonly property var lines: [
        [{ stored: "", name: qsTr("The theme's own background"), colors: [], kind: "theme" }]
            .concat(looks.filter(l => !l.gradient).map(swatchOf)),
        looks.filter(l => l.gradient).map(swatchOf),
        hasPicture ? [{ stored: "image", name: qsTr("Your picture"), colors: [], kind: "picture" }] : []
    ]
    readonly property var names: ({
        graphite: qsTr("Graphite"), midnight: qsTr("Midnight"), ocean: qsTr("Ocean"), forest: qsTr("Forest"),
        teal: qsTr("Teal"), plum: qsTr("Plum"), wine: qsTr("Wine"), cocoa: qsTr("Cocoa"),
        aurora: qsTr("Aurora"), sunset: qsTr("Sunset"), lagoon: qsTr("Lagoon"), dusk: qsTr("Dusk"),
        ember: qsTr("Ember"), nebula: qsTr("Nebula"), meadow: qsTr("Meadow"), steel: qsTr("Steel")
    })
    readonly property var dims: [
        { text: qsTr("Off"), value: "off" },
        { text: qsTr("Light"), value: "light" },
        { text: qsTr("Medium"), value: "medium" },
        { text: qsTr("Strong"), value: "strong" }
    ]
    // What the line at the top says: the name of the swatch or the purpose of the row in focus.
    property string hint: ""
    // The swatch in focus, by line and place, so Up and Down keep the column.
    property int column: 0

    signal back()
    signal notify(string text)

    title: qsTr("Start page background")
    background: BigscreenUI.AmbientBackground {}

    BigscreenUI.BackHandler.enabled: visible
    BigscreenUI.BackHandler.onActivated: page.back()

    function swatchOf(look) {
        return { stored: look.stored, name: names[look.id] || look.id, colors: look.colors, kind: "look" };
    }

    function start() {
        revision++;
        // On the chosen swatch.
        for (let l = 0; l < lines.length; l++) {
            const i = lines[l].findIndex(s => s.stored === current.stored);
            if (i >= 0) {
                focusSwatch(l, i);
                return;
            }
        }
        focusSwatch(0, 0);
    }

    function swatchAt(line, i) {
        const repeater = [colourLine, gradientLine, pictureLine][line];
        return repeater ? repeater.itemAt(i) : null;
    }

    function focusSwatch(line, i) {
        const item = swatchAt(line, Math.max(0, Math.min(i, lines[line].length - 1)));
        if (item) {
            item.forceActiveFocus();
        }
    }

    // Up or Down from a swatch: the swatch above or below, else the first row under the swatches.
    function moveLine(from, by) {
        let l = from + by;
        while (l >= 0 && l < lines.length && lines[l].length === 0) {
            l += by;
        }
        if (l >= 0 && l < lines.length) {
            focusSwatch(l, column);
        } else if (l >= lines.length) {
            chooseRow.forceActiveFocus();
        }
    }

    function pick(stored) {
        Session.setValue("home_background", stored);
        revision++;
    }

    function askPicture() {
        lastRow = chooseRow;
        const files = JSON.parse(Backdrop.pictures());
        const options = files.map(f => ({ text: f.name, detail: qsTr("In your Pictures folder"), value: f.path }));
        options.push({ text: qsTr("Choose a file…"), value: "" });
        choice.ask(qsTr("Choose a picture"), qsTr("Sofa keeps its own copy of the middle of the picture, at up to 4K."),
                   options, path => path === "" ? fileDialog.open() : setPicture(path));
    }

    // Keeps the picture in the file `path` and shows it; the picture kept before stays when this one can't be used.
    function setPicture(path) {
        notify(qsTr("Setting the start page background…"));
        Qt.callLater(() => {
            const why = Backdrop.setPicture(path);
            if (why === "") {
                pick("image");
                notify(qsTr("Start page background set"));
            } else {
                notify(why === "large" ? qsTr("This picture is too large for a background") : qsTr("This picture couldn't be read"));
            }
        });
    }

    function removePicture() {
        Backdrop.removePicture();
        if (Session.value("home_background") === "image") {
            Session.setValue("home_background", "");
        }
        revision++;
        chooseRow.forceActiveFocus();
    }

    component Swatch: Item {
        id: swatch
        required property var modelData
        required property int index
        property int line: 0
        readonly property bool chosen: page.current.stored === modelData.stored

        width: Kirigami.Units.gridUnit * 6
        height: Kirigami.Units.gridUnit * 3.5
        activeFocusOnTab: true
        scale: activeFocus ? 1.1 : 1
        z: activeFocus ? 1 : 0
        // Only a colour to see: named for a screen reader, the chosen one checked.
        Accessible.role: Accessible.RadioButton
        Accessible.name: modelData.name
        Accessible.checkable: true
        Accessible.checked: chosen
        Accessible.focusable: true
        Accessible.onPressAction: page.pick(modelData.stored)

        onActiveFocusChanged: if (activeFocus) {
            page.column = index;
            page.reveal(swatch);
            page.hint = modelData.name;
        }
        Keys.onLeftPressed: if (index > 0) page.focusSwatch(line, index - 1)
        Keys.onRightPressed: if (index < page.lines[line].length - 1) page.focusSwatch(line, index + 1)
        Keys.onUpPressed: page.moveLine(line, -1)
        Keys.onDownPressed: page.moveLine(line, 1)
        Keys.onReturnPressed: page.pick(modelData.stored)
        Keys.onEnterPressed: page.pick(modelData.stored)
        Keys.onSpacePressed: page.pick(modelData.stored)

        Behavior on scale {
            NumberAnimation { duration: Kirigami.Units.shortDuration }
        }

        BigscreenUI.AmbientBackground {
            anchors.fill: parent
            visible: swatch.modelData.kind === "theme"
            clip: true
        }
        BackgroundLook {
            anchors.fill: parent
            visible: swatch.modelData.kind === "look"
            colors: swatch.modelData.colors
            radius: Kirigami.Units.cornerRadius
        }
        Image {
            anchors.fill: parent
            visible: swatch.modelData.kind === "picture"
            source: visible && page.visible ? Backdrop.pictureUrl() + "#" + Backdrop.revision : ""
            sourceSize.width: Kirigami.Units.gridUnit * 12
            fillMode: Image.PreserveAspectCrop
            asynchronous: true
            cache: false
        }
        Rectangle {
            anchors.fill: parent
            color: "transparent"
            radius: Kirigami.Units.cornerRadius
            border.width: swatch.activeFocus ? 3 : 1
            border.color: swatch.activeFocus ? Kirigami.Theme.highlightColor : Qt.alpha(Kirigami.Theme.textColor, 0.2)
        }
        // The chosen one is ticked.
        Rectangle {
            anchors.centerIn: parent
            visible: swatch.chosen
            width: Kirigami.Units.iconSizes.medium
            height: width
            radius: width / 2
            color: Qt.alpha(Kirigami.Theme.backgroundColor, 0.6)

            Kirigami.Icon {
                anchors.centerIn: parent
                width: Kirigami.Units.iconSizes.smallMedium
                height: width
                source: "checkmark"
                color: Kirigami.Theme.textColor
            }
        }
        TapHandler {
            onTapped: {
                swatch.forceActiveFocus();
                page.pick(swatch.modelData.stored);
            }
        }
    }

    component LineTitle: BigscreenUI.Label {
        Layout.topMargin: Kirigami.Units.largeSpacing
        type: BigscreenUI.Label.Small
        color: Kirigami.Theme.disabledTextColor
        Accessible.role: Accessible.Heading
    }

    // Brings the thing in focus into sight on a screen too small for the whole page.
    function reveal(item) {
        const y = item.mapToItem(body, 0, 0).y;
        if (y < flick.contentY) {
            flick.contentY = Math.max(0, y - Kirigami.Units.gridUnit * 2);
        } else if (y + item.height > flick.contentY + flick.height) {
            flick.contentY = y + item.height - flick.height + Kirigami.Units.gridUnit;
        }
    }

    Flickable {
        id: flick
        anchors.fill: parent
        anchors.leftMargin: page.contentMargins.left
        anchors.rightMargin: page.contentMargins.right
        anchors.bottomMargin: page.contentMargins.bottom
        contentHeight: body.implicitHeight
        clip: true

        Behavior on contentY {
            NumberAnimation { duration: Kirigami.Units.shortDuration }
        }

    ColumnLayout {
        id: body
        width: flick.width
        spacing: Kirigami.Units.largeSpacing

        BigscreenUI.Label {
            Layout.fillWidth: true
            // Keeps its line when empty, so nothing moves.
            text: page.hint !== "" ? page.hint : " "
            color: Kirigami.Theme.disabledTextColor
            elide: Text.ElideRight
            Accessible.ignored: true
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.gridUnit * 2

            ColumnLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.largeSpacing

                LineTitle { text: qsTr("Colours") }
                Flow {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.largeSpacing
                    Repeater {
                        id: colourLine
                        model: page.lines[0]
                        delegate: Swatch { line: 0 }
                    }
                }
                LineTitle { text: qsTr("Gradients") }
                Flow {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.largeSpacing
                    Repeater {
                        id: gradientLine
                        model: page.lines[1]
                        delegate: Swatch { line: 1 }
                    }
                }
                LineTitle { text: qsTr("Your picture") }
                Flow {
                    Layout.fillWidth: true
                    Layout.minimumHeight: Kirigami.Units.gridUnit * 3.5
                    spacing: Kirigami.Units.largeSpacing
                    Repeater {
                        id: pictureLine
                        model: page.lines[2]
                        delegate: Swatch { line: 2 }
                    }
                    BigscreenUI.Label {
                        visible: !page.hasPicture
                        height: Kirigami.Units.gridUnit * 3.5
                        verticalAlignment: Text.AlignVCenter
                        text: qsTr("None yet. Choose a picture below.")
                        color: Kirigami.Theme.disabledTextColor
                    }
                }
            }

            // The start page in small: its background as chosen (dimmed like the real one) under bars for its rows.
            Rectangle {
                Layout.alignment: Qt.AlignTop
                Layout.topMargin: Kirigami.Units.gridUnit * 2
                Layout.preferredWidth: Kirigami.Units.gridUnit * 20
                Layout.preferredHeight: width * 9 / 16
                color: "transparent"
                border.width: 2
                border.color: Qt.alpha(Kirigami.Theme.textColor, 0.3)
                radius: Kirigami.Units.cornerRadius
                Accessible.ignored: true

                StartBackground {
                    anchors.fill: parent
                    anchors.margins: 2
                    clip: true
                    showing: page.visible
                    revision: page.revision
                }
                Column {
                    x: Kirigami.Units.gridUnit
                    y: Kirigami.Units.gridUnit
                    spacing: Kirigami.Units.largeSpacing

                    Rectangle {
                        width: Kirigami.Units.gridUnit * 7
                        height: Kirigami.Units.gridUnit * 0.8
                        radius: height / 2
                        color: Qt.alpha(Kirigami.Theme.textColor, 0.25)
                    }
                    Repeater {
                        model: [qsTr("Quick access"), qsTr("Bookmarks")]

                        delegate: Column {
                            required property string modelData
                            spacing: Kirigami.Units.smallSpacing

                            BigscreenUI.Label {
                                text: modelData
                                type: BigscreenUI.Label.Small
                            }
                            Row {
                                spacing: Kirigami.Units.smallSpacing
                                Repeater {
                                    model: 5
                                    delegate: Rectangle {
                                        width: Kirigami.Units.gridUnit * 3
                                        height: Kirigami.Units.gridUnit * 1.6
                                        radius: 4
                                        color: Qt.alpha(Kirigami.Theme.textColor, 0.15)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.maximumWidth: Kirigami.Units.gridUnit * 44
            Layout.topMargin: Kirigami.Units.gridUnit
            spacing: Kirigami.Units.smallSpacing

            SettingsRow {
                id: chooseRow
                Layout.fillWidth: true
                icon.name: "insert-image"
                text: qsTr("Choose a picture")
                onActiveFocusChanged: if (activeFocus) {
                    page.hint = qsTr("A picture from this computer, a USB stick or a network folder, kept at up to 4K.");
                    page.reveal(this);
                }
                onClicked: page.askPicture()
                Keys.onUpPressed: page.moveLine(page.lines.length, -1)
                Keys.onDownPressed: (removeRow.visible ? removeRow : dimRow).forceActiveFocus()
            }
            SettingsRow {
                id: removeRow
                Layout.fillWidth: true
                visible: page.hasPicture
                icon.name: "edit-delete"
                text: qsTr("Remove picture")
                onActiveFocusChanged: if (activeFocus) {
                    page.hint = qsTr("Deletes your picture from Sofa; the start page goes back to the theme's background.");
                    page.reveal(this);
                }
                onClicked: page.removePicture()
                Keys.onUpPressed: chooseRow.forceActiveFocus()
                Keys.onDownPressed: dimRow.forceActiveFocus()
            }
            SettingsRow {
                id: dimRow
                Layout.fillWidth: true
                icon.name: "contrast"
                text: qsTr("Dim")
                value: (page.dims.find(d => d.value === page.current.dim) || page.dims[2]).text
                onActiveFocusChanged: if (activeFocus) {
                    page.hint = qsTr("Veils your picture so the titles on the start page stay easy to read.");
                    page.reveal(this);
                }
                onClicked: {
                    page.lastRow = dimRow;
                    choice.ask(qsTr("Dim"), "", page.dims, value => {
                        Session.setValue("home_dim", value);
                        page.revision++;
                    }, Math.max(0, page.dims.findIndex(d => d.value === page.current.dim)), true);
                }
                Keys.onUpPressed: (removeRow.visible ? removeRow : chooseRow).forceActiveFocus()
                Keys.onDownPressed: {}
            }
        }

    }
    }

    property Item lastRow: chooseRow

    ChoiceDialog {
        id: choice
        onClosed: if (page.visible && page.lastRow) page.lastRow.forceActiveFocus()
    }

    FileDialog {
        id: fileDialog
        title: qsTr("Choose a picture")
        nameFilters: [qsTr("Pictures (*.jpg *.jpeg *.png *.webp *.bmp *.gif)")]
        onAccepted: page.setPicture(selectedFile.toString())
    }
}
