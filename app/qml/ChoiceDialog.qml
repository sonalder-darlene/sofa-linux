// SPDX-License-Identifier: GPL-3.0-only
//
// A question with a list of answers, on KDE's TV dialog: Up and Down between answers, OK picks one, Back cancels.
// Answers that can't be picked show greyed and are skipped. Also used for a plain message (one "OK" answer).

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI

BigscreenUI.Dialog {
    id: dialog

    property string message: ""
    // [{text, detail, value, enabled (default true), depth (indent, default 0)}]
    property var options: []
    // The answer focused first.
    property int initialIndex: 0
    // The answer that is chosen now (a setting's value), marked as selected for a screen reader; -1 for none.
    property int chosenIndex: -1
    // Called with the chosen answer's value; replaced each time the dialog is asked.
    property var choiceHandler: null
    property bool picked: false

    signal cancelled()

    // Asks `title` with `options`; `choice(value)` runs when one is picked. With `chosen`, the answer first in focus
    // is the one chosen now (a setting's value).
    function ask(title, message, options, choice, initial, chosen) {
        dialog.title = title;
        dialog.message = message || "";
        dialog.options = options;
        dialog.choiceHandler = choice || null;
        let first = initial !== undefined ? initial : 0;
        while (first < options.length && options[first].enabled === false) {
            first++;
        }
        dialog.initialIndex = first < options.length ? first : 0;
        dialog.chosenIndex = chosen === true ? dialog.initialIndex : -1;
        // Before it opens, so the answer in focus first is the only one a screen reader hears.
        list.currentIndex = dialog.initialIndex;
        open();
    }

    function tell(title, message) {
        ask(title, message, [{ text: qsTr("OK"), value: true }], null, 0);
    }

    function pick(index) {
        const option = options[index];
        if (!option || option.enabled === false) {
            return;
        }
        picked = true;
        const handler = choiceHandler;
        close();
        if (handler) {
            handler(option.value);
        }
    }

    // The answers are the buttons: no row of buttons under them.
    footer: null
    openFocusItem: list
    onAboutToShow: picked = false
    onOpened: {
        list.currentIndex = initialIndex;
        list.positionViewAtIndex(initialIndex, ListView.Center);
    }
    onClosed: if (!picked) cancelled()

    contentItem: ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        BigscreenUI.Label {
            Layout.fillWidth: true
            visible: dialog.message !== ""
            text: dialog.message
            wrapMode: Text.Wrap
            color: Kirigami.Theme.disabledTextColor
        }

        ListView {
            id: list
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(contentHeight, dialog.parent ? dialog.parent.height * 0.6 : contentHeight)
            clip: true
            model: dialog.options
            keyNavigationEnabled: true
            spacing: Kirigami.Units.smallSpacing
            boundsBehavior: Flickable.StopAtBounds
            highlightRangeMode: ListView.ApplyRange
            preferredHighlightBegin: Kirigami.Units.gridUnit * 2
            preferredHighlightEnd: height - Kirigami.Units.gridUnit * 2
            Accessible.role: Accessible.List
            // The line under the question, said with the list when the dialog opens (the dialog itself is no Item).
            Accessible.description: dialog.message

            // Skips answers that can't be picked.
            Keys.onUpPressed: move(-1)
            Keys.onDownPressed: move(1)
            // Channel and page keys move a screen at a time (a long list of folders to move to), past answers that
            // can't be picked.
            Keys.onPressed: event => {
                const down = event.key === Qt.Key_PageDown || event.key === Qt.Key_ChannelDown;
                if (!down && event.key !== Qt.Key_PageUp && event.key !== Qt.Key_ChannelUp) {
                    return;
                }
                event.accepted = true;
                const rowHeight = currentItem ? currentItem.height + spacing : Kirigami.Units.gridUnit * 3;
                const page = Math.max(1, Math.floor(height / rowHeight) - 1);
                const to = Math.max(0, Math.min(count - 1, currentIndex + (down ? page : -page)));
                for (let i = to; down ? i > currentIndex : i < currentIndex; i += down ? -1 : 1) {
                    if (dialog.options[i].enabled !== false) {
                        currentIndex = i;
                        return;
                    }
                }
            }
            function move(delta) {
                let i = currentIndex + delta;
                while (i >= 0 && i < count && dialog.options[i].enabled === false) {
                    i += delta;
                }
                if (i >= 0 && i < count) {
                    currentIndex = i;
                }
            }

            delegate: ListRow {
                required property var modelData
                required property int index
                width: ListView.view.width
                focus: ListView.isCurrentItem
                showIcon: false
                title: modelData.text
                detail: modelData.detail || ""
                enabled: modelData.enabled !== false
                leftPadding: horizontalPadding + (modelData.depth || 0) * Kirigami.Units.gridUnit
                // A choice's detail is a sentence: it may take two lines.
                descriptionItem.wrapMode: Text.Wrap
                descriptionItem.maximumLineCount: 3
                descriptionItem.elide: Text.ElideRight
                Accessible.selectable: dialog.chosenIndex >= 0
                Accessible.selected: index === dialog.chosenIndex
                onActivated: dialog.pick(index)
            }
        }
    }
}
