import QtQuick
import QtQuick.Controls

ComboBox {
    id: box
    implicitHeight: 36
    leftPadding: 12
    rightPadding: 32
    opacity: enabled ? 1 : 0.55
    background: Rectangle {
        radius: 6
        color: box.hovered ? "#39393f" : "#303034"
        border.color: box.activeFocus || box.down ? "#3295ff" : "#494950"
    }
    contentItem: Text {
        text: box.displayText
        textFormat: Text.PlainText
        font: box.font
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
        color: "#f4f4f7"
    }
    indicator: Canvas {
        width: 12
        height: 8
        x: box.width-width-11
        anchors.verticalCenter: parent.verticalCenter
        onPaint: {
            const ctx=getContext("2d")
            ctx.strokeStyle="#d1d4dd";ctx.lineWidth=1.5
            ctx.beginPath();ctx.moveTo(1,1);ctx.lineTo(6,6);ctx.lineTo(11,1);ctx.stroke()
        }
    }
    delegate: ItemDelegate {
        id: row
        required property int index
        width: box.width-2
        height: 36
        highlighted: box.highlightedIndex===index
        contentItem: Text {
            text: box.textAt(row.index)
            elide: Text.ElideRight
            textFormat: Text.PlainText
            color: "#f5f6fa"
            verticalAlignment: Text.AlignVCenter
        }
        background: Rectangle {
            color: row.highlighted || row.hovered ? "#315b89" : row.index===box.currentIndex ? "#333f50" : "#28292e"
        }
    }
    popup: Popup {
        y: box.height+3
        width: box.width
        padding: 1
        margins: 8
        implicitHeight: Math.min(290, list.contentHeight+2)
        contentItem: ListView {
            id: list
            clip: true
            model: box.delegateModel
            currentIndex: box.highlightedIndex
            ScrollBar.vertical: ScrollBar {}
        }
        background: Rectangle { color: "#28292e"; border.color: "#54565e"; radius: 6 }
    }
}
