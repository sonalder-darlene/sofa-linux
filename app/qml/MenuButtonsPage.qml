// SPDX-License-Identifier: GPL-3.0-only
//
// Settings → Menu buttons: the menu's buttons in the user's order, each shown or hidden (Home and Settings always
// shown), kept in the `menu_buttons` setting. Under the list, the menu's row of buttons as it will look.

import QtQuick
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI
import Sofa

ArrangeEditor {
    id: page

    // The buttons the menu has: [{id, icon, label}].
    property var buttons: []

    signal notify(string text)

    title: qsTr("Menu buttons")
    hint: qsTr("OK picks a button up to move it. ▶ shows or hides it.")
    hintSwitch: qsTr("OK shows or hides this button in the menu.")
    hintReset: qsTr("Every button back in its first place, and all of them shown.")
    resetText: qsTr("Reset to the default menu")
    resetConfirm: qsTr("Put every button back in its first place and show them all?")
    previewTitle: qsTr("Your menu")

    function start() {
        load([{ kind: "menu", title: "", stored: Session.value("menu_buttons"), things: buttons }], false);
    }

    onSaved: (section, stored) => Session.setValue("menu_buttons", stored)
    onResetRequested: {
        Session.setValue("menu_buttons", "");
        load([{ kind: "menu", title: "", stored: "", things: buttons }], true);
        notify(qsTr("Menu reset"));
    }

    preview: Row {
        spacing: Kirigami.Units.largeSpacing

        Repeater {
            model: page.shownIds(0)

            delegate: Row {
                id: slot
                required property string modelData
                readonly property bool lit: page.litId === modelData
                readonly property var button: page.buttons.find(b => b.id === modelData)
                spacing: Kirigami.Units.smallSpacing

                Repeater {
                    // The zoom group shows as its three buttons.
                    model: slot.modelData === "zoom" ? ["zoom-out", "zoom-original", "zoom-in"] : [slot.button ? slot.button.icon : ""]

                    delegate: Rectangle {
                        required property string modelData
                        width: Kirigami.Units.iconSizes.large
                        height: width
                        radius: width / 2
                        color: slot.lit ? Kirigami.Theme.highlightColor : Qt.alpha(Kirigami.Theme.textColor, 0.08)
                        scale: slot.lit ? 1.12 : 1

                        Kirigami.Icon {
                            anchors.centerIn: parent
                            width: Kirigami.Units.iconSizes.smallMedium
                            height: width
                            source: parent.modelData
                            color: slot.lit ? Kirigami.Theme.highlightedTextColor : Kirigami.Theme.textColor
                        }
                    }
                }
            }
        }
    }
}
