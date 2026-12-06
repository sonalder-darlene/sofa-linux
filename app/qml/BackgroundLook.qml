// SPDX-License-Identifier: GPL-3.0-only
//
// One of the start page's built-in looks, drawn: a single colour, or a gradient of two or three colours from the
// top left to the bottom right.

import QtQuick
import QtQuick.Shapes

Item {
    id: look

    // "#rrggbb" colours: one for a plain colour, two or three for a gradient.
    property var colors: []
    property real radius: 0

    Rectangle {
        anchors.fill: parent
        visible: look.colors.length === 1
        radius: look.radius
        color: look.colors.length === 1 ? look.colors[0] : "transparent"
    }

    Shape {
        anchors.fill: parent
        visible: look.colors.length > 1
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            strokeWidth: -1
            fillGradient: LinearGradient {
                x1: 0
                y1: 0
                x2: look.width
                y2: look.height
                GradientStop { position: 0; color: look.colors.length > 1 ? look.colors[0] : "transparent" }
                GradientStop {
                    position: 0.5
                    color: look.colors.length > 2 ? look.colors[1]
                         : look.colors.length > 1 ? Qt.tint(look.colors[0], Qt.alpha(look.colors[1], 0.5)) : "transparent"
                }
                GradientStop { position: 1; color: look.colors.length > 1 ? look.colors[look.colors.length - 1] : "transparent" }
            }
            PathRectangle {
                width: look.width
                height: look.height
                radius: look.radius
            }
        }
    }
}
