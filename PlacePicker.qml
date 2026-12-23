pragma ComponentBehavior: Bound

import QtQuick
import Quickshell

// Which town the weather is for. What is typed goes to Open-Meteo when Enter is pressed, and not before.
Column {
    id: picker

    required property var shell
    required property var config
    required property var theme
    property var found: []
    property string said: ""

    spacing: 8

    function look(name: string): void {
        found = [];
        if (name.trim().length < 2)
            return;
        said = "Looking\u2026";
        const request = new XMLHttpRequest();
        request.onreadystatechange = () => {
            if (request.readyState !== XMLHttpRequest.DONE || !picker)
                return;
            try {
                if (request.status !== 200)
                    throw request.status;
                picker.found = (JSON.parse(request.responseText).results ?? []).map(r => ({
                            name: [...new Set([r.name, r.admin1, r.country].filter(n => n))].join(", "),
                            country: r.country_code,
                            latitude: r.latitude,
                            longitude: r.longitude
                        }));
                picker.said = picker.found.length ? "" : "No town by that name";
            } catch (e) {
                picker.said = "Open-Meteo couldn't be reached";
            }
        };
        request.open("GET", `https://geocoding-api.open-meteo.com/v1/search?name=${encodeURIComponent(name.trim())}&count=5&format=json&language=${Qt.locale().name.slice(0, 2).toLowerCase()}`);
        request.send();
    }

    Rectangle {
        width: parent.width
        height: 30
        radius: 9
        color: Qt.alpha(picker.theme.text, 0.09)
        border.width: field.activeFocus ? 1 : 0
        border.color: picker.theme.accent

        TextInput {
            id: field

            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            verticalAlignment: TextInput.AlignVCenter
            clip: true
            maximumLength: 80
            color: picker.theme.text
            selectionColor: picker.theme.accent
            selectedTextColor: picker.theme.surface
            font.family: "Rubik"
            font.pixelSize: 13
            onAccepted: picker.look(text)
            onTextEdited: picker.said = ""

            Text {
                anchors.fill: parent
                verticalAlignment: Text.AlignVCenter
                visible: !field.text
                elide: Text.ElideRight
                text: picker.config.weatherPlace?.name ? `${picker.config.weatherPlace.name}. Type another to change it` : "Type a town and press Enter"
                textFormat: Text.PlainText
                color: picker.theme.muted
                font: field.font
            }

            MouseArea {
                anchors.fill: parent
                cursorShape: Qt.IBeamCursor
                onPressed: mouse => {
                    field.forceActiveFocus();
                    mouse.accepted = false;
                }
            }
        }
    }

    Text {
        visible: text !== ""
        text: picker.said
        color: picker.theme.muted
        font.family: "Rubik"
        font.pixelSize: 12
    }

    Repeater {
        model: picker.found

        ToolButton {
            required property var modelData

            theme: picker.theme
            width: Math.min(implicitWidth, picker.width)
            text: modelData.name
            onClicked: {
                const { name, latitude, longitude, country } = modelData;
                picker.config.weatherFahrenheit = country === "US";
                picker.shell.set("weatherPlace", { name, latitude, longitude });
                picker.found = [];
                field.text = "";
            }
        }
    }
}
