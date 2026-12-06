// SPDX-License-Identifier: GPL-3.0-only
//
// Downloads: what is downloading and what was downloaded, newest first. OK on a row opens a finished file, pauses
// a download or lets it go on. Beside each row, two buttons: pause or go on (try again for a failed one, delete
// the file for a finished one), and cancel (take a finished or failed one off the list; the file stays). The
// header has Clear finished and says where the files are.

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI
import Sofa

BigscreenUI.Page {
    id: screen

    // The downloads (DownloadList).
    required property var downloads
    readonly property int count: downloads.items.length

    signal back()
    // Sofa's notice: `text` in a short message.
    signal notice(string text)

    function start() {
        at = 0;
        settle();
        // With nothing to focus, a screen reader is told what the screen holds.
        if (visible && count === 0) screen.Accessible.announce([list.Accessible.name, empty.text].join(". "));
    }

    // The line under a download's name: the site, the size, and what it is doing.
    function meta(item) {
        const parts = [];
        const host = DownloadFiles.host(item.url);
        if (host !== "") {
            parts.push(host);
        }
        if (item.state === "done") {
            parts.push(DownloadFiles.sizeText(item.received));
        } else if (item.total > 0) {
            parts.push(qsTr("%1 of %2").arg(DownloadFiles.sizeText(item.received)).arg(DownloadFiles.sizeText(item.total)));
        } else if (item.received > 0) {
            parts.push(DownloadFiles.sizeText(item.received));
        }
        if (item.state === "running") {
            if (item.speed > 0) {
                const left = DownloadFiles.timeLeft(item.total, item.received, item.speed);
                parts.push(DownloadFiles.sizeText(item.speed) + "/s" + (left !== "" ? " · " + qsTr("%1 left").arg(left) : ""));
            } else {
                parts.push(qsTr("Connecting…"));
            }
        } else if (item.state === "paused") {
            parts.push(qsTr("Paused"));
        } else if (item.state === "failed") {
            parts.push(qsTr("Failed: %1").arg(item.error));
        } else if (!DownloadFiles.exists(item.folder, item.name)) {
            parts.push(qsTr("File no longer exists"));
        }
        return parts.join("  ·  ");
    }

    // OK on a row.
    function primary(item) {
        if (item.state === "done") {
            if (!DownloadFiles.exists(item.folder, item.name)) {
                screen.notice(qsTr("File no longer exists"));
            } else if (!Qt.openUrlExternally("file://" + encodeURI(item.folder + "/" + item.name).replace(/[?#]/g, encodeURIComponent))) {
                screen.notice(qsTr("No app on this computer can open this file"));
            }
        } else if (item.state === "running") {
            downloads.pause(item);
        } else {
            downloads.resume(item);
        }
    }

    function askDelete(item) {
        choice.ask(qsTr("Delete %1 from this computer?").arg(item.name), "",
                   [{ text: qsTr("Delete"), value: true }, { text: qsTr("Cancel"), value: false }],
                   yes => {
                       if (yes) {
                           keepingPlace(() => {
                               if (!downloads.remove(item)) {
                                   screen.notice(qsTr("The file could not be deleted"));
                               }
                           });
                       }
                   }, 1);
    }

    // The row in focus, kept while downloads come and go (the list starts over at its top when its length changes).
    property int at: 0

    // Runs `change` (something that may take a download off the list) and keeps the focus where it was.
    function keepingPlace(change) {
        const place = list.currentIndex;
        change();
        at = place;
        settle();
    }

    function settle() {
        if (!visible) {
            return;
        }
        if (count === 0) {
            screen.forceActiveFocus();
        } else {
            list.currentIndex = Math.max(0, Math.min(at, count - 1));
            list.positionViewAtIndex(list.currentIndex, ListView.Contain);
            list.forceActiveFocus();
        }
    }

    onCountChanged: settle()

    background: BigscreenUI.AmbientBackground {}

    BigscreenUI.BackHandler.enabled: visible
    BigscreenUI.BackHandler.onActivated: screen.back()

    ColumnLayout {
        anchors.fill: parent
        anchors.leftMargin: screen.contentMargins.left
        anchors.rightMargin: screen.contentMargins.right
        anchors.topMargin: screen.contentMargins.top
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.gridUnit

            BigscreenUI.Label {
                Layout.fillWidth: true
                text: qsTr("Downloads")
                type: BigscreenUI.Label.Title
                Accessible.role: Accessible.Heading
            }
            BigscreenUI.Button {
                id: clearButton
                visible: (screen.downloads.revision, screen.downloads.items.some(i => i.state === "done"))
                icon.name: "edit-clear-history"
                text: qsTr("Clear finished")
                Keys.onDownPressed: list.forceActiveFocus()
                onClicked: {
                    screen.at = 0;
                    screen.downloads.clearFinished();
                    screen.settle();
                }
            }
        }
        BigscreenUI.Label {
            Layout.fillWidth: true
            Layout.bottomMargin: Kirigami.Units.gridUnit
            text: qsTr("Saved to %1").arg(DownloadFiles.folderLabel())
            color: Kirigami.Theme.disabledTextColor
        }

        BigscreenUI.PlaceholderMessage {
            id: empty
            Layout.alignment: Qt.AlignHCenter
            Layout.topMargin: Kirigami.Units.gridUnit * 4
            Layout.preferredWidth: implicitWidth
            visible: screen.count === 0
            iconName: "folder-download"
            text: qsTr("Nothing downloaded yet")
        }

        ListView {
            id: list
            Layout.fillWidth: true
            Layout.fillHeight: true
            // The focused row's outline needs a little room at the sides.
            Layout.leftMargin: -Kirigami.Units.smallSpacing
            Layout.rightMargin: -Kirigami.Units.smallSpacing
            visible: screen.count > 0
            model: screen.count
            clip: true
            spacing: Kirigami.Units.smallSpacing
            boundsBehavior: Flickable.StopAtBounds
            highlightRangeMode: ListView.ApplyRange
            preferredHighlightBegin: Kirigami.Units.gridUnit * 3
            preferredHighlightEnd: height - Kirigami.Units.gridUnit * 3
            bottomMargin: screen.contentMargins.bottom
            Accessible.role: Accessible.List
            Accessible.name: qsTr("Downloads")

            Keys.onUpPressed: {
                if (currentIndex > 0) {
                    decrementCurrentIndex();
                } else if (clearButton.visible) {
                    clearButton.forceActiveFocus();
                }
            }
            Keys.onDownPressed: incrementCurrentIndex()
            onCurrentIndexChanged: if (activeFocus) screen.at = currentIndex

            delegate: FocusScope {
                id: entry

                required property int index
                // (The list can be shorter for a moment than the rows on screen.)
                readonly property var item: screen.downloads.items[index] || null
                // A download changes inside while it stays the same item: what shows of it follows this count.
                readonly property int tick: screen.downloads.revision
                readonly property string phase: (tick, item ? item.state : "")

                width: ListView.view.width
                implicitHeight: row.implicitHeight
                focus: ListView.isCurrentItem
                // A row that comes into focus starts on the download itself, not on a button beside it.
                ListView.onIsCurrentItemChanged: if (ListView.isCurrentItem) body.focus = true

                RowLayout {
                    id: row
                    anchors.fill: parent
                    spacing: Kirigami.Units.largeSpacing

                    ListRow {
                        id: body
                        Layout.fillWidth: true
                        focus: true
                        iconName: entry.item ? DownloadFiles.icon(entry.item.name, entry.item.mime) : ""
                        title: entry.item ? entry.item.name : ""
                        detail: (entry.tick, entry.item ? screen.meta(entry.item) : "")
                        descriptionItem.elide: Text.ElideRight
                        Keys.onRightPressed: (first.visible ? first : second).forceActiveFocus()
                        onActivated: if (entry.item) screen.primary(entry.item)

                        // How far it is: a line along the bottom, dimmed while it doesn't move, sweeping when
                        // the size isn't known.
                        Rectangle {
                            id: track
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.bottom: parent.bottom
                            anchors.margins: Kirigami.Units.smallSpacing
                            height: Math.max(2, Math.round(Kirigami.Units.smallSpacing / 2))
                            radius: height / 2
                            visible: entry.phase !== "done" && entry.phase !== ""
                            color: Qt.alpha(Kirigami.Theme.textColor, 0.15)
                            clip: true

                            readonly property bool sweeping: (entry.tick, entry.phase === "running" && entry.item.total <= 0)
                            readonly property real fraction: (entry.tick, entry.item && entry.item.total > 0
                                                              ? Math.min(1, entry.item.received / entry.item.total) : 0)

                            Rectangle {
                                height: parent.height
                                radius: parent.radius
                                width: track.sweeping ? parent.width / 3 : parent.width * track.fraction
                                color: entry.phase !== "running" ? Kirigami.Theme.disabledTextColor
                                     : body.activeFocus ? Kirigami.Theme.highlightedTextColor : Kirigami.Theme.highlightColor
                                XAnimator on x {
                                    running: track.sweeping && track.visible
                                    loops: Animation.Infinite
                                    from: -track.width / 3
                                    to: track.width
                                    duration: 1500
                                }
                                onWidthChanged: if (!track.sweeping) x = 0
                            }
                        }
                    }
                    BigscreenUI.Button {
                        id: first
                        visible: entry.phase !== "failed" || (entry.item !== null && screen.downloads.canRetry(entry.item))
                        icon.name: entry.phase === "running" ? "media-playback-pause"
                                 : entry.phase === "paused" ? "media-playback-start"
                                 : entry.phase === "failed" ? "view-refresh" : "edit-delete"
                        Accessible.name: entry.phase === "running" ? qsTr("Pause")
                                       : entry.phase === "paused" ? qsTr("Resume")
                                       : entry.phase === "failed" ? qsTr("Retry") : qsTr("Delete file")
                        Keys.onLeftPressed: body.forceActiveFocus()
                        Keys.onRightPressed: second.forceActiveFocus()
                        onClicked: {
                            const item = entry.item;
                            if (!item) {
                                return;
                            }
                            if (item.state === "running") {
                                screen.downloads.pause(item);
                            } else if (item.state === "done") {
                                screen.askDelete(item);
                            } else {
                                screen.downloads.resume(item);
                            }
                        }
                    }
                    BigscreenUI.Button {
                        id: second
                        icon.name: "window-close-symbolic"
                        Accessible.name: entry.phase === "done" ? qsTr("Remove from list (keep file)")
                                       : entry.phase === "failed" ? qsTr("Remove") : qsTr("Cancel")
                        Keys.onLeftPressed: (first.visible ? first : body).forceActiveFocus()
                        onClicked: {
                            const item = entry.item;
                            if (!item) {
                                return;
                            }
                            screen.keepingPlace(() => {
                                if (item.state === "done") {
                                    screen.downloads.forget(item);
                                } else {
                                    screen.downloads.remove(item);
                                }
                            });
                        }
                    }
                }
            }
        }

        // What the button in focus does: the buttons beside a row show only an icon.
        BigscreenUI.Label {
            Layout.fillWidth: true
            Layout.bottomMargin: Kirigami.Units.largeSpacing
            horizontalAlignment: Text.AlignRight
            readonly property Item inFocus: screen.Window.activeFocusItem
            text: inFocus && inFocus instanceof BigscreenUI.Button && inFocus !== clearButton ? inFocus.Accessible.name : " "
            color: Kirigami.Theme.disabledTextColor
        }
    }

    ChoiceDialog {
        id: choice
        onClosed: if (screen.visible) (screen.count > 0 ? list : screen).forceActiveFocus()
    }
}
