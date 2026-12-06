// SPDX-License-Identifier: GPL-3.0-only
//
// A Settings row that opens a page or a question: its name, a line saying what it is for, and at the end what is
// chosen now.

import QtQuick
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI

BigscreenUI.ButtonDelegate {
    id: row

    // What is chosen now, such as "Default".
    property string value: ""

    Accessible.role: Accessible.Button
    Accessible.name: value !== "" ? text + ", " + value : text
    Accessible.description: description
    descriptionItem.maximumLineCount: 2
    trailing: BigscreenUI.Label {
        visible: row.value !== ""
        text: row.value
        color: Kirigami.Theme.disabledTextColor
        Accessible.ignored: true
    }
}
