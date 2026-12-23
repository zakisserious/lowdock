import QtQuick

// One frame of a pet's picture, which has them in rows of ten
Item {
    id: frame

    property int at
    property string kind
    property bool pixels

    clip: true

    Image {
        x: -(frame.at % 10) * frame.width
        y: -Math.floor(frame.at / 10) * frame.height
        width: frame.width * 10
        height: frame.height * 8
        source: Qt.resolvedUrl(`pets/${["cat", "dog", "bunny", "penguin", "duck", "slime"].includes(frame.kind) ? frame.kind : "cat"}${frame.pixels ? "-pixels" : ""}.png`)
        mipmap: !frame.pixels
        smooth: !frame.pixels
    }
}
