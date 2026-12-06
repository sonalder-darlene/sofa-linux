// SPDX-License-Identifier: GPL-3.0-only
//
// Puts text on the system clipboard, through a text editor that is never shown.

import QtQuick

TextEdit {
    visible: false
    Accessible.ignored: true

    function put(value) {
        text = value;
        selectAll();
        copy();
        text = "";
    }
}
