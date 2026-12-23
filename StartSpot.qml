import QtQuick

// Something on the Start menu that opens an app or a file. The pointer and the arrow keys share one choice
Rectangle {
    id: spot

    required property var menu
    property string app
    property int at
    property string within: "" // the folder it is in
    property string cut: "" // the whole of a name that doesn't fit
    property bool movable: false
    property bool held: false
    readonly property bool on: menu.chosen === at && menu.folder === within && menu.footAt < 0

    signal carried(x: real, y: real)
    signal letGo(kept: bool)

    onOnChanged: if (on) menu.arrived(spot)
    Component.onCompleted: if (on) menu.arrived(spot)

    radius: 11
    color: "transparent"

    Rectangle {
        anchors.fill: parent
        visible: spot.on
        radius: parent.radius
        border.width: 1
        border.color: Qt.alpha(spot.menu.theme.accent, 0.3)
        gradient: Gradient {
            orientation: Gradient.Horizontal

            GradientStop { position: 0; color: Qt.alpha(spot.menu.theme.accent, 0.24) }
            GradientStop { position: 1; color: Qt.alpha(spot.menu.theme.accent2, 0.15) }
        }
    }

    MouseArea {
        id: mouse

        property point from
        property bool moved: false // this press was a drag, not a click

        anchors.fill: parent
        hoverEnabled: true
        preventStealing: spot.movable
        acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
        onPressed: e => {
            from = Qt.point(e.x, e.y);
            moved = false;
        }
        // Not on entering, as a list that scrolls under a resting pointer would take the choice
        onPositionChanged: e => {
            if (spot.movable && pressedButtons === Qt.LeftButton && !spot.held && Math.hypot(e.x - from.x, e.y - from.y) > 8) {
                spot.held = moved = true;
                spot.menu.hush(spot);
            }
            if (spot.held)
                spot.carried(e.x, e.y);
            else if (!pressed)
                spot.menu.choose(spot.at);
        }
        onReleased: finish(true)
        onCanceled: finish(false)
        onContainsMouseChanged: containsMouse && spot.cut ? spot.menu.tell(spot, spot.cut) : spot.menu.hush(spot)
        onClicked: e => {
            if (moved)
                return;
            if (e.button === Qt.RightButton)
                spot.menu.openRows(spot.app, spot.within, spot.mapToItem(spot.menu.body, e.x, e.y));
            else
                spot.menu.open(spot.app, e.button === Qt.MiddleButton);
        }

        function finish(kept: bool): void {
            if (!spot.held)
                return;
            spot.held = false;
            spot.letGo(kept);
        }
    }
}
