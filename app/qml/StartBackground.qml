// SPDX-License-Identifier: GPL-3.0-only
//
// What the start page is drawn on, as chosen in Settings → Start page background: KDE's TV background in the
// theme's colours, one of the built-in colours and gradients, or the user's own picture filling the page from its
// centre, under a veil in the theme's background colour so titles stay readable. Private browsing keeps its own
// look whatever is chosen. The picture is only held while `showing` is set: with a page in front it is let go.

import QtQuick
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI
import Sofa

Item {
    id: background

    property bool privateMode: false
    // Whether what this is the background of is on screen.
    property bool showing: true
    // Bumped to read the settings again.
    property int revision: 0
    // Dims the picture as the page does (the small preview in Settings shows it both ways).
    property bool veiled: true

    readonly property bool dark: Kirigami.Theme.backgroundColor.hslLightness < 0.5
    readonly property var choice: (revision, Backdrop.revision,
        JSON.parse(Backdrop.read(Session.value("home_background"), Session.value("home_dim"), dark)))
    readonly property string kind: privateMode ? "theme" : choice.kind

    BigscreenUI.AmbientBackground {
        anchors.fill: parent
        visible: background.kind === "theme"
        // A private session's start page looks apart, so it is never mistaken for the normal one.
        color: background.privateMode ? Qt.darker(Kirigami.Theme.backgroundColor, 1.6) : Kirigami.Theme.backgroundColor
        tint: background.privateMode ? "#8e44ad" : Kirigami.Theme.highlightColor
    }

    BackgroundLook {
        anchors.fill: parent
        visible: background.kind === "look"
        colors: background.kind === "look" ? background.choice.colors : []
    }

    Rectangle {
        anchors.fill: parent
        visible: background.kind === "picture"
        // Under the picture while it loads.
        color: Kirigami.Theme.backgroundColor

        Image {
            id: picture
            anchors.fill: parent
            // No address while out of sight: the picture's memory is given back.
            source: background.kind === "picture" && background.showing ? Backdrop.pictureUrl() + "#" + Backdrop.revision : ""
            // Never held larger than it is shown: a 4K picture on a 1080p screen is read at 1080p.
            sourceSize.width: Math.max(1, Math.round(background.width * Screen.devicePixelRatio))
            sourceSize.height: Math.max(1, Math.round(background.height * Screen.devicePixelRatio))
            fillMode: Image.PreserveAspectCrop
            asynchronous: true
            // The file changes under the same name: no copy is kept by address.
            cache: false
            opacity: status === Image.Ready ? 1 : 0
            Accessible.ignored: true

            Behavior on opacity {
                NumberAnimation { duration: Kirigami.Units.longDuration }
            }
        }

        Rectangle {
            anchors.fill: parent
            color: Kirigami.Theme.backgroundColor
            opacity: background.veiled ? background.choice.veil : 0
        }
    }
}
