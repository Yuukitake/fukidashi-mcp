import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs

Item {
    id: root
    anchors.fill: parent
    signal back()
    signal saveRequested()
    signal renderRequested()
    signal exportRequested()
    signal variantRequested(string variant)
    signal pageRequested(int index)
    signal bubbleEdited(int index, string text, color ink, real fontSize)
    signal bubbleAdded(real x, real y, real width, real height, string text)

    property var pages: backend.project && backend.project.pages ? backend.project.pages : []
    property int currentPage: 0
    property string variant: "Rendered"
    readonly property var page: pages.length ? (pages[currentPage] || {}) : ({})
    readonly property string imagePath: variant === "Rendered" ? ((!dirty && page.rendered_image_path) || page.corrected_cleaned_image_path || page.cleaned_image_path || page.image_path || "") :
                                          variant === "Cleaned" ? (page.corrected_cleaned_image_path || page.cleaned_image_path || page.image_path || "") : (page.image_path || "")
    property var bubbles: page.bubbles || []
    property var workingBubbles: []
    property var removedBubbles: []
    property var selectedSnapshot: null
    property bool revertCleaned: true
    property var annotations: []
    Component.onCompleted: reloadPage()
    property var strokes: page.correction_strokes || []
    property int selectedBubble: -1
    property string editText: ""
    property string editNote: ""
    property bool peekSource: false
    property bool reviewOpen:false
    property var pendingReview: null
    property string variantBeforePeek: "Rendered"
    property string editColor: "black"
    property real editFontSize: 24
    property bool addMode: false
    property bool eraseOriginal:false
    property bool noteMode:false
    property int selectedAnnotation:-1
    property int draft: -1
    property bool recognizing: false
    function readRegion() {
        if (backend.busy || selectedBubble<0) return
        autoSave.stop()
        recognizing=true
        backend.translateRegion(currentPage, rect(workingBubbles[selectedBubble]), true)
    }
    function recognizeOnly() {
        if (backend.busy || selectedBubble<0) return
        autoSave.stop();recognizing=true
        backend.translateRegion(currentPage,rect(workingBubbles[selectedBubble]),false)
    }
    property int submitted: 0
    property bool dragging: false
    enabled: (!backend.busy || saving) && pending === -1
    Timer { id: autoSave; interval: 550; onTriggered: if(root.dirty && !root.dragging) root.save(-1) }
    function changedEdit() {
        dirty=true
        variant="Rendered"
        revision++
        autoSave.restart()
    }
    function copyValue(value) { return JSON.parse(JSON.stringify(value)) }
    function deleteBox() {
        if(backend.busy || saving || dragging || selectedBubble<0 || selectedBubble>=workingBubbles.length)return
        if(draft>=0){discardDraft();return}
        const b=workingBubbles[selectedBubble]
        const snapshot=copyValue(!editText.trim() && selectedSnapshot?.id===b.id ? selectedSnapshot : b)
        const sourceBox=copyValue(b.original_clean_bbox || b.source_repair_bbox || b.text_bbox || b.bbox)
        const entry={id:b.id,bbox:sourceBox,restore_source:revertCleaned,removed_reason:"operator_deleted",snapshot:snapshot,original_index:selectedBubble}
        removedBubbles=removedBubbles.concat([entry])
        workingBubbles=workingBubbles.filter((v,i)=>i!==selectedBubble)
        resetSelection()
        inspector.contentItem.contentY=0
        changedEdit()
    }
    function undoDelete() {
        if(backend.busy || saving || !removedBubbles.length)return
        const entry=removedBubbles[removedBubbles.length-1]
        if(!entry.snapshot)return
        const next=workingBubbles.slice()
        const index=Math.min(Math.max(0,Number(entry.original_index||0)),next.length)
        next.splice(index,0,copyValue(entry.snapshot))
        removedBubbles=removedBubbles.slice(0,-1)
        workingBubbles=next
        resetSelection()
        selectBubble(index)
        changedEdit()
    }
    function resetSelection() {
        selectedSnapshot=null
        selectedBubble=-1
        selectedAnnotation=-1
        editText=""
        editNote=""
        editColor="black"
        editFontSize=24
        addMode=false
        noteMode=false
        draft=-1
    }
    function setVariant(name) { variant=name;variantRequested(name) }
    function jumpReview(delta) {
        if(backend.busy||saving||dirty)return
        for(let n=1;n<=pages.length;n++) {
            const p=(currentPage+delta*n+pages.length)%pages.length
            if((pages[p].qa_annotations||[]).length || (pages[p].bubbles||[]).some(b=>b.flagged||b.needs_review||b.note)){selectPage(p);return}
        }
    }
    function reviewItems() {
        const out=[]
        for(let p=0;p<pages.length;p++) {
            const bs=pages[p].bubbles||[]
            for(let b=0;b<bs.length;b++) if(bs[b].flagged||bs[b].needs_review||bs[b].note)
                out.push({page:p,bubble:b,annotation:-1,title:"Page "+(p+1)+" · "+(bs[b].issue_type||"Needs review"),note:bs[b].note||bs[b].source_ocr||bs[b].source_text||bs[b].text||"Flagged"})
            const annotations=pages[p].qa_annotations||[]
            for(let a=0;a<annotations.length;a++)
                out.push({page:p,bubble:-1,annotation:a,title:"Page "+(p+1)+" · "+(annotations[a].issue_type||"Annotation"),note:annotations[a].note||"Region note"})
        }
        return out
    }
    function selectAnnotation(index) {
        if(index<0||index>=annotations.length)return
        selectedBubble=-1;selectedAnnotation=index;editNote=""
    }
    function openReviewItem(item) {
        if(backend.busy||saving)return
        reviewOpen=false
        if(item.page===currentPage) {
            if(item.bubble>=0)selectBubble(item.bubble)
            else selectAnnotation(item.annotation)
            return
        }
        pendingReview=item
        selectPage(item.page)
    }
    function discardDraft() {
        if(draft<0)return
        workingBubbles=workingBubbles.slice(0,draft)
        resetSelection()
        if(dirty)autoSave.restart()
    }
    function textFieldFocused(){return input.activeFocus||bubbleNote.activeFocus||annotationNote.activeFocus}
    Shortcut{sequence:"Ctrl+S";context:Qt.WindowShortcut;enabled:!root.textFieldFocused();onActivated:root.save(-1)}
    Shortcut{sequence:"Delete";context:Qt.WindowShortcut;enabled:!root.textFieldFocused() && root.selectedBubble>=0 && !root.reviewOpen && !root.addMode && !root.noteMode;onActivated:root.deleteBox()}
    Shortcut{sequence:"1";context:Qt.WindowShortcut;enabled:!root.textFieldFocused();onActivated:root.setVariant("Source")}
    Shortcut{sequence:"2";context:Qt.WindowShortcut;enabled:!root.textFieldFocused();onActivated:root.setVariant("Cleaned")}
    Shortcut{sequence:"3";context:Qt.WindowShortcut;enabled:!root.textFieldFocused();onActivated:root.setVariant("Rendered")}
    focus:true
    Keys.onPressed:event=>{
        if(event.key===Qt.Key_Space&&!root.textFieldFocused()&&!event.isAutoRepeat&&!root.peekSource){
            root.variantBeforePeek=root.variant;root.peekSource=true;root.setVariant("Source");event.accepted=true
        }
    }
    Keys.onReleased:event=>{
        if(event.key===Qt.Key_Space&&root.peekSource&&!event.isAutoRepeat){
            root.peekSource=false;root.setVariant(root.variantBeforePeek);event.accepted=true
        }
    }

    readonly property color bg: "#17191d"
    readonly property color panel: "#252528"
    readonly property color panelRaised: "#292d34"
    readonly property color line: "#383d46"
    readonly property color textMain: "#f1f3f5"
    readonly property color textMuted: "#a5abb5"
    readonly property color accent: "#238aff"

    property bool dirty:false
    property int pending:-1
    property bool saving:false
    property int revision:0
    Connections {target:backend
      function onRegionReady(result) {
          if(!root.recognizing || root.selectedBubble<0)return
          root.recognizing=false
          const b=root.workingBubbles[root.selectedBubble]
          b.source_text=result.source
          b.source_ocr=result.raw
          b.confidence=result.confidence
          b.needs_review=result.review || result.confidence<0.75
          b.auto_flagged=b.needs_review
          b.auto_review=result.review_notes || (result.review ? ["Verify numbers"] : [])
          b.flagged=b.needs_review
          if(result.translation!==undefined){root.editText=result.translation;root.commitBubble()}
          root.changedEdit()
          root.save(-1)
      }
      function onProjectChanged() {
        if(!root.saving) {
            root.resetSelection()
            Qt.callLater(root.reloadPage)
            return
        }
        root.saving=false
        const next=root.pending
        root.pending=-1
        if(root.revision!==root.submitted || root.dragging) {
            autoSave.restart()
            return
        }
        root.dirty=false
        if(next>=0)root.selectPage(next)
        else if(next===-2)Qt.callLater(backend.exportProject)
        else if(next===-3)Qt.callLater(root.back)
        else root.reloadPage()
      }
      function onNetworkMessage(message){
          if(root.recognizing&&!backend.busy)root.recognizing=false
          if(root.saving&&!backend.busy){root.saving=false;root.pending=-1;root.pendingReview=null;autoSave.stop()}
      }
    }
    function reloadPage(){
        if(dirty)return
        const id=selectedBubble>=0 ? workingBubbles[selectedBubble]?.id : undefined
        workingBubbles=JSON.parse(JSON.stringify(bubbles))
        removedBubbles=copyValue(page.removed_bubbles||[])
        annotations=JSON.parse(JSON.stringify(page.qa_annotations||[]))
        selectedBubble=id ? workingBubbles.findIndex(b=>b.id===id) : -1
        if(selectedBubble>=0)selectedSnapshot=copyValue(workingBubbles[selectedBubble])
        if(selectedBubble<0 && (selectedAnnotation<0 || selectedAnnotation>=annotations.length))resetSelection()
        pageImageItem.source=""
        pageImageItem.source=Qt.binding(function(){return backend.fileUrl(root.imagePath)})
    }
    function save(after){
        if(backend.busy || dragging || saving)return
        if(draft>=0 && !editText.trim()) {
            if(after===-1)return
            discardDraft()
        }
        commitBubble()
        autoSave.stop()
        submitted=revision
        pending=after
        saving=true
        backend.savePage(currentPage,workingBubbles,strokes,annotations,removedBubbles)
    }
    function rect(b) { return b.bbox || b.text_bbox || {x1:0,y1:0,x2:0,y2:0} }
    function norm(n,axis) { const r=rect(n); const size=axis==="x" ? pageImageItem.sourceSize.width : pageImageItem.sourceSize.height; return size>0 ? Number(axis==="x" ? r.x1 : r.y1)/size : 0 }
    function extent(n,axis) { const r=rect(n); const size=axis==="x" ? pageImageItem.sourceSize.width : pageImageItem.sourceSize.height; return size>0 ? Number(axis==="x" ? r.x2-r.x1 : r.y2-r.y1)/size : 0 }
    function setRect(b,x,y,w,h) {
        if(!b.original_clean_bbox)b.original_clean_bbox=copyValue(b.source_repair_bbox || b.text_bbox || rect(b))
        if(!b.bbox)b.bbox={}
        b.bbox.x1=x*pageImageItem.sourceSize.width;b.bbox.y1=y*pageImageItem.sourceSize.height;b.bbox.x2=(x+w)*pageImageItem.sourceSize.width;b.bbox.y2=(y+h)*pageImageItem.sourceSize.height; }
    function selectPage(index) {
        if(backend.busy||saving||index<0||index>=pages.length)return
        discardDraft()
        commitBubble()
        if(dirty){save(index);return}
        resetSelection()
        dirty = false
        currentPage=index
        pageRequested(index)
        reloadPage()
        if(pendingReview&&pendingReview.page===index){
            const target=pendingReview;pendingReview=null
            Qt.callLater(function(){if(target.bubble>=0)root.selectBubble(target.bubble);else root.selectAnnotation(target.annotation)})
        }
    }
    function cleanSource(b) {
        // Retain the original lettering position even after the box moves.
        b.source_repair_bbox=Object.assign({},b.source_repair_bbox || b.text_bbox || b.bbox)
        b.manual=true
        b.preserve_source=false
        b.preserve_by_default=false
        b.keep_source=false
        b.render_dirty=true
    }
    function commitBubble() {
        if (selectedBubble < 0 || selectedBubble >= workingBubbles.length) return
        // An empty field is an intermediate edit. Never submit it for typesetting.
        if(!editText.trim())return
        const b=workingBubbles[selectedBubble]
        if(editText===(b.translation||b.text||"") && editColor===(b.text_color||"black") && editFontSize===Number(b.font_size||24) && editNote===(b.note||""))return
        if(b.preserve_source || b.keep_source || b.preserve_by_default) {
            if(!editText.trim() || editText===(b.translation||b.text||""))return
            cleanSource(b)
        }
        b.translation=editText;b.text=editText;b.text_color=editColor.toString();b.note=editNote
        b.font_size=editFontSize;b._editor_font_size_override=editFontSize;b.render_dirty=true
        b.preserve_source=false;b.preserve_by_default=false
        if(editText.trim())draft=-1
        changedEdit()
        bubbleEdited(selectedBubble, editText, editColor, editFontSize)
    }
    function selectBubble(index) {
        if(index<0||index>=workingBubbles.length)return
        if(draft>=0 && index!==draft)discardDraft()
        commitBubble()
        selectedAnnotation=-1
        selectedBubble = index
        inspector.contentItem.contentY=0
        const b = workingBubbles[index]
        selectedSnapshot=copyValue(b)
        revertCleaned=true
        editText = b.translation || b.text || ""
        editNote = b.note || ""
        editColor = b.text_color || "black"
        editFontSize = Number(b.font_size || 24)
    }
    function addBubbleAt(x, y, w, h) {
        commitBubble()
        bubbleAdded(x, y, w, h, "")
        const b={manual:root.eraseOriginal,id:"manual-"+Date.now(),source_text:"",text:"",translation:"",kind:"dialogue",bbox:{x1:x*pageImageItem.sourceSize.width,y1:y*pageImageItem.sourceSize.height,x2:(x+w)*pageImageItem.sourceSize.width,y2:(y+h)*pageImageItem.sourceSize.height},confidence:1,reading_order:workingBubbles.length,flagged:false,needs_review:true,render_dirty:true}
        resetSelection()
        workingBubbles=workingBubbles.concat([b])
        draft=workingBubbles.length-1
        selectedBubble=draft
        revision++
        variant="Rendered"
        if(eraseOriginal)readRegion()
        else input.forceActiveFocus()
    }

    Rectangle { anchors.fill: parent; color: root.bg }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 58
            color: root.panel
            border.color: root.line
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 10; anchors.rightMargin: 10
                spacing: 6
                ToolButton {
                    text: "‹"
                    font.pixelSize: 25
                    palette.buttonText: root.textMain
                    enabled:!backend.busy; onClicked:{root.commitBubble();if(root.dirty)root.save(-3);else root.back()}
                    ToolTip.visible: hovered; ToolTip.text: "Back to projects"
                }
                Label {
                    text: backend.job.split(/[\\/]/).pop().split("--")[0] || "Chapter editor"
                    color: root.textMain; font.pixelSize: 17; font.weight: Font.DemiBold
                    elide: Text.ElideMiddle
                    Layout.fillWidth: true
                }
                Label {
                    visible: root.width > 1120
                    text: pages.length ? (currentPage + 1) + " / " + pages.length : "No pages"
                    color: root.textMuted
                }
                SpinBox {
                    from: pages.length ? 1 : 0; to: pages.length; value: pages.length ? currentPage+1 : 0
                    editable:true; enabled:!backend.busy&&!root.saving; implicitWidth:112
                    onValueModified:if(value>0)root.selectPage(value-1)
                    ToolTip.visible:hovered;ToolTip.text:"Jump to page"
                }
                ToolButton{text:"Next";enabled:!backend.busy;onClicked:root.jumpReview(1);ToolTip.visible:hovered;ToolTip.text:"Next page with flags or notes"}
                Button{text:root.width<1000?"Review":"Chapter review";onClicked:root.reviewOpen=true}
                Popup {
                    id:reviewPopup;parent:root;visible:root.reviewOpen
                    x:Math.max(180,root.width-400);y:56;width:370;height:Math.min(root.height-80,520)
                    modal:true;focus:true;closePolicy:Popup.CloseOnEscape|Popup.CloseOnPressOutside
                    onClosed:root.reviewOpen=false
                    background:Rectangle{color:"#24262b";border.color:root.line;radius:8}
                    contentItem:ColumnLayout {
                        Label{text:"Chapter review";font.pixelSize:17;font.bold:true;color:root.textMain}
                        ListView {
                            Layout.fillWidth:true;Layout.fillHeight:true;clip:true;spacing:4
                            model:root.reviewItems()
                            delegate:ItemDelegate {
                                required property var modelData
                                width:ListView.view.width;height:64
                                contentItem:Column {
                                    Label{text:modelData.title;color:"#f2f2f4";elide:Text.ElideRight}
                                    Label{text:modelData.note;color:root.textMuted;elide:Text.ElideRight;width:parent.width}
                                }
                                onClicked:{
                                    root.openReviewItem(modelData)
                                }
                            }
                        }
                    }
                }
                Button { text: "Refresh"; enabled: !backend.busy&&!root.dirty; onClicked: backend.refresh() }
                Button { text: root.saving ? "Saving…" : root.dirty ? (root.width<1000?"Save":"Save now") : "Saved"; enabled: !backend.busy && root.dirty && root.draft<0; highlighted: root.dirty; onClicked: root.save(-1) }
                Button { text: root.width<1000 ? "Export" : "Approve && Export"; enabled: !backend.busy; onClicked:{root.commitBubble();if(root.dirty)root.save(-2);else backend.exportProject()} }
                Label { text: backend.status; color: root.textMuted; elide: Text.ElideRight; Layout.maximumWidth: root.width<1000?70:160; visible:root.width>940 }
            }
        }

        RowLayout {
            Layout.fillWidth: true; Layout.fillHeight: true; spacing: 0
            Rectangle {
                Layout.preferredWidth: 178; Layout.fillHeight: true
                color: root.panel; border.color: root.line
                ColumnLayout {
                    anchors.fill: parent; anchors.margins: 12; spacing: 10
                    Label { text: "PAGES"; color: root.textMuted; font.pixelSize: 11; font.bold: true }
                    ListView {
                        id: pageList
                        Layout.fillWidth: true; Layout.fillHeight: true
                        model: root.pages; spacing: 8; clip: true
                        delegate: ItemDelegate {
                            required property int index
                            required property var modelData
                            width: pageList.width; height: 116
                            padding: 7
                            background: Rectangle {
                                radius: 6
                                color: index === root.currentPage ? "#303b50" : "#25292f"
                                border.color: index === root.currentPage ? root.accent : root.line
                            }
                            contentItem: Column {
                                spacing: 5
                                Image {
                                    width: parent.width; height: 83
                                source: backend.fileUrl(modelData.rendered_image_path || modelData.image_path || ""); sourceSize.width:160
                                    fillMode: Image.PreserveAspectFit
                                    asynchronous: true; cache: false
                                }
                                Label {
                                text: "Page " + (index + 1) + (modelData.desktop_auto && modelData.desktop_auto.status==="complete" ? "  ✓" : "")
                                    color: root.textMain; font.pixelSize: 12
                                }
                            }
                            onClicked: root.selectPage(index)
                        }
                    }
                }
            }

            ColumnLayout {
                Layout.fillWidth: true; Layout.fillHeight: true; spacing: 0
                Rectangle {
                    Layout.fillWidth: true; Layout.preferredHeight: 48
                    color: root.bg; border.color: root.line
                    RowLayout {
                        anchors.fill: parent; anchors.leftMargin: 16; anchors.rightMargin: 16
                        Label { text: "View"; visible: viewport.width>650; color: root.textMuted }
                        Repeater {
                            model: ["Source", "Cleaned", "Rendered"]
                            delegate: Button {
                                required property string modelData
                                text: modelData
                                Layout.preferredWidth: viewport.width<520 ? 56 : viewport.width<650 ? 69 : 90
                                checkable: true; checked: root.variant === modelData
                                onClicked: {
                                    root.setVariant(modelData)
                                }
                            }
                        }
                        Item { Layout.fillWidth: true }
                        Button { text: root.addMode && root.eraseOriginal ? "Cancel" : (viewport.width<520?"Segment":"+ Segment")
                            enabled: !backend.busy && !root.dirty
                            Layout.preferredWidth:viewport.width<520?72:92
                            highlighted:root.addMode && root.eraseOriginal
                            onClicked:{root.discardDraft();root.noteMode=false;root.addMode=!(root.addMode && root.eraseOriginal);root.eraseOriginal=true}
                            ToolTip.visible:hovered;ToolTip.text:"Drag around text to OCR and translate just this region with the active service."
                        }
                        Button { text: root.addMode && !root.eraseOriginal ? "Cancel" : (viewport.width<520?"Text":"+ Text")
                            Layout.preferredWidth:viewport.width<520?56:68
                            onClicked:{root.discardDraft();root.noteMode=false;root.addMode=!(root.addMode && !root.eraseOriginal);root.eraseOriginal=false}
                        }
                        Button {text:root.noteMode?"Cancel":(viewport.width<520?"Note":"+ Note");Layout.preferredWidth:viewport.width<520?50:-1;onClicked:{root.addMode=false;root.noteMode=!root.noteMode;root.selectedAnnotation=-1}}
                    }
                }

                Rectangle {
                    id: viewport
                    Layout.fillWidth: true; Layout.fillHeight: true
                    color: "#161618"
                    clip: true
                    Image {
                        id: pageImageItem
                        anchors.centerIn: parent
                        property real fitScale: sourceSize.width > 0 && sourceSize.height > 0
                                                ? Math.min((parent.width-32)/sourceSize.width, (parent.height-32)/sourceSize.height) : 1
                        width: sourceSize.width > 0 ? sourceSize.width * fitScale : 0
                        height: sourceSize.height > 0 ? sourceSize.height * fitScale : 0
                        source: backend.fileUrl(root.imagePath)
                        fillMode: Image.PreserveAspectFit
                        asynchronous: true; cache: false
                    }
                    Repeater {
                        model:root.annotations
                        delegate:Rectangle {
                            required property int index
                            required property var modelData
                            x:pageImageItem.x+modelData.x*pageImageItem.width
                            y:pageImageItem.y+modelData.y*pageImageItem.height
                            width:modelData.width*pageImageItem.width;height:modelData.height*pageImageItem.height
                            color:"#3043261e";border.color:"#f0a35c";radius:4
                            Text {anchors.fill:parent;anchors.margins:5;text:modelData.note||"Review";color:"#ffd6ad";wrapMode:Text.Wrap}
                            MouseArea {anchors.fill:parent;onClicked:root.selectAnnotation(index)}
                        }
                    }
                    Repeater {
                        model: root.workingBubbles
                        delegate: Rectangle {
                            required property int index
                            required property var modelData
                            x: pageImageItem.x + root.norm(modelData,"x") * pageImageItem.width
                            y: pageImageItem.y + root.norm(modelData,"y") * pageImageItem.height
                            width: root.extent(modelData,"x") * pageImageItem.width
                            height: root.extent(modelData,"y") * pageImageItem.height
                            // Temporary backing for lettering that LaMa has not yet removed.
                            readonly property var previewBubble: root.workingBubbles[index] || modelData
                            readonly property string previewText: index===root.selectedBubble ? root.editText : (previewBubble.translation || "")
                            color: root.dirty && root.variant==="Rendered" && modelData.manual && previewText.length>0
                                   ? ((index===root.selectedBubble ? root.editColor : modelData.text_color)==="white" ? "#222225" : "#fafafa")
                                   : "transparent"
                            border.color: (modelData.auto_flagged || (modelData.flagged && modelData.needs_review)) ? "#efb451" : index === root.selectedBubble ? root.accent : "#5085b5"
                            border.width: index === root.selectedBubble ? 2 : 1
                            radius: 3
                            Text {
                                anchors.fill: parent
                                clip:true
                                visible: root.dirty && root.variant==="Rendered" && (index===root.selectedBubble || !modelData.preserve_source)
                                text: parent.previewText
                                textFormat: Text.PlainText
                                color: (index===root.selectedBubble ? root.editColor : modelData.text_color)==="white" ? "white" : "black"
                                font.pixelSize: Math.max(1,Math.round((index===root.selectedBubble ? root.editFontSize : Number(modelData.font_size || 24))*pageImageItem.fitScale))
                                horizontalAlignment:Text.AlignHCenter
                                verticalAlignment:Text.AlignVCenter
                                wrapMode:Text.Wrap
                            }
                            MouseArea {
                                anchors.fill: parent
                                onClicked: {
                                    root.selectBubble(index)
                                }
                                drag.target: root.addMode ? undefined : parent; drag.minimumX:pageImageItem.x;drag.minimumY:pageImageItem.y;drag.maximumX:pageImageItem.x+pageImageItem.width-parent.width;drag.maximumY:pageImageItem.y+pageImageItem.height-parent.height
                                property bool moved:false;drag.onActiveChanged:if(drag.active){moved=true;root.dragging=true}
                                onCanceled:{root.dragging=false; if(root.dirty)autoSave.restart()}
                                onReleased: {
                                    if(!moved)return
                                    moved=false
                                    root.setRect(root.workingBubbles[index], (parent.x-pageImageItem.x)/pageImageItem.width,
                                            (parent.y-pageImageItem.y)/pageImageItem.height,
                                            parent.width/pageImageItem.width, parent.height/pageImageItem.height)
                                    root.workingBubbles = root.workingBubbles.slice()
                                    root.dragging=false;root.changedEdit()
                                }
                            }
                            Rectangle {
                                width: 12; height: 12; radius: 2; color: root.accent
                                anchors.right: parent.right; anchors.bottom: parent.bottom
                                visible: index === root.selectedBubble
                                MouseArea {
                                  anchors.fill:parent;cursorShape:Qt.SizeFDiagCursor
                                  onPressed:root.dragging=true
                                  onCanceled:{root.dragging=false;if(root.dirty)autoSave.restart()}
                                  onPositionChanged:function(mouse){
                                    if(!pressed)return
                                    let box=parent.parent, pos=mapToItem(box,mouse.x,mouse.y)
                                    box.width=Math.max(12,Math.min(pos.x,pageImageItem.x+pageImageItem.width-box.x))
                                    box.height=Math.max(12,Math.min(pos.y,pageImageItem.y+pageImageItem.height-box.y))
                                  }
                                  onReleased:{
                                    let box=parent.parent
                                    root.setRect(root.workingBubbles[index],(box.x-pageImageItem.x)/pageImageItem.width,(box.y-pageImageItem.y)/pageImageItem.height,box.width/pageImageItem.width,box.height/pageImageItem.height)
                                    root.dragging=false;root.changedEdit();root.workingBubbles=root.workingBubbles.slice()
                                  }
                                }
                            }
                        }
                    }
                    MouseArea {
                        anchors.fill: parent
                        enabled: (root.addMode || root.noteMode) && pageImageItem.status===Image.Ready
                        cursorShape:Qt.CrossCursor
                        property point start
                        property point end
                        function clampPoint(m) {
                            return Qt.point(Math.max(pageImageItem.x,Math.min(m.x,pageImageItem.x+pageImageItem.width)),
                                            Math.max(pageImageItem.y,Math.min(m.y,pageImageItem.y+pageImageItem.height)))
                        }
                        onPressed:m=>{start=clampPoint(m);end=start}
                        onPositionChanged:m=>end=clampPoint(m)
                        Rectangle {
                            id: rubber
                            visible:parent.pressed
                            x:Math.min(parent.start.x,parent.end.x); y:Math.min(parent.start.y,parent.end.y)
                            width:Math.abs(parent.start.x-parent.end.x);height:Math.abs(parent.start.y-parent.end.y)
                            color:"#30238aff";border.color:root.accent
                        }
                        onReleased:m=>{
                            end=clampPoint(m)
                            if(rubber.width>8 && rubber.height>8) {
                                const x=(rubber.x-pageImageItem.x)/pageImageItem.width,y=(rubber.y-pageImageItem.y)/pageImageItem.height
                                const w=rubber.width/pageImageItem.width,h=rubber.height/pageImageItem.height
                                if(root.noteMode) {
                                    const a={x:x,y:y,width:w,height:h,issue_type:"General",note:"",clean:false}
                                    root.annotations=root.annotations.concat([a]);root.selectAnnotation(root.annotations.length-1)
                                    root.noteMode=false;root.dirty=true;root.revision++;autoSave.restart()
                                } else root.addBubbleAt(x,y,w,h)
                            }
                        }
                    }
                    Label {
                        anchors.centerIn: parent
                        visible: !pageImageItem.source || pageImageItem.status === Image.Error
                        text: "Page image unavailable"
                        color: root.textMuted
                    }
                }
            }

            Rectangle {
                Layout.preferredWidth: 286; Layout.fillHeight: true
                color: root.panel; border.color: root.line
                ScrollView {
                    id: inspector
                    anchors.fill: parent; anchors.margins: 14
                    ColumnLayout {
                        width: 252; spacing: 12
                        Label { text: "INSPECTOR"; color: root.textMuted; font.pixelSize: 11; font.bold: true }
                        Label { text: root.selectedBubble >= 0 ? "Text bubble" : root.selectedAnnotation>=0 ? "Region note" : "No selection"; color: root.textMain; font.pixelSize: 16; font.bold: true }
                        Label { Layout.fillWidth:true;wrapMode:Text.WordWrap;color:root.textMuted
                            text:root.recognizing ? backend.status : root.addMode ? (root.eraseOriginal ? "Drag around the text. OCR runs locally and sends that text to the active API." : "Drag a box on the page.") : root.draft>=0 ? (root.eraseOriginal ? "Retry the selection or enter a translation manually." : "Type to add text over the image.") : "Changes preview immediately and save automatically."
                        }
                        Button { visible:root.draft>=0;text:"Discard region";onClicked:root.discardDraft() }
                        CheckBox {
                            visible:root.selectedBubble>=0 && root.draft<0
                            text:"Revert cleaned on delete"
                            checked:root.revertCleaned
                            onToggled:root.revertCleaned=checked
                        }
                        Button {
                            visible:root.selectedBubble>=0 && root.draft<0
                            text:"Delete box"
                            enabled:!backend.busy
                            onClicked:root.deleteBox()
                        }
                        Label {
                            visible:root.selectedBubble>=0 && root.draft<0
                            Layout.fillWidth:true;wrapMode:Text.WordWrap;color:root.textMuted
                            text:!root.editText.trim() ? "Blank text won’t be saved. Use Delete box to remove it."
                                : root.revertCleaned ? "Deletion restores the original artwork in this box." : "Deletion keeps the cleaned background."
                        }
                        Button {
                            visible:root.draft<0 && root.removedBubbles.length>0 && !!root.removedBubbles[root.removedBubbles.length-1]?.snapshot
                            text:"Undo last box deletion";enabled:!backend.busy
                            onClicked:root.undoDelete()
                        }
                        Button { visible:root.selectedBubble>=0 && !root.recognizing && !root.dirty
                            text:"OCR only";onClicked:root.recognizeOnly() }
                        Button { visible:root.selectedBubble>=0 && !root.recognizing && !root.dirty
                            text:"OCR && translate selection";onClicked:root.readRegion() }
                        Button {
                            visible:root.selectedBubble>=0 && root.draft<0 && !root.dirty && !!root.editText.trim()
                            text:"Clean original lettering"
                            ToolTip.visible:hovered
                            ToolTip.text:"Repair a saved overlap locally, keeping the current translation."
                            onClicked:{
                                root.cleanSource(root.workingBubbles[root.selectedBubble])
                                root.changedEdit()
                                root.save(-1)
                            }
                        }
                        Label {visible:root.selectedBubble>=0 && !!root.workingBubbles[root.selectedBubble]?.source_ocr;text:"Raw OCR";color:root.textMuted}
                        TextArea {
                            visible:root.selectedBubble>=0 && !!root.workingBubbles[root.selectedBubble]?.source_ocr
                            Layout.fillWidth:true;Layout.preferredHeight:60;readOnly:true
                            text:root.selectedBubble>=0?(root.workingBubbles[root.selectedBubble]?.source_ocr||""):""
                            wrapMode:TextEdit.Wrap;textFormat:Text.PlainText;color:root.textMuted
                        }
                        CheckBox {
                            visible:root.selectedAnnotation>=0;text:"Clean text under this region"
                            checked:root.selectedAnnotation>=0 && !!root.annotations[root.selectedAnnotation]?.clean
                            onToggled:if(root.selectedAnnotation>=0){const next=root.annotations.slice();next[root.selectedAnnotation]=Object.assign({},next[root.selectedAnnotation],{clean:checked,restore_source:checked?false:!!next[root.selectedAnnotation].restore_source});root.annotations=next;root.dirty=true;root.revision++;autoSave.restart()}
                        }
                        CheckBox {
                            visible:root.selectedAnnotation>=0;text:"Revert cleaned in this region";Layout.fillWidth:true
                            checked:root.selectedAnnotation>=0 && !!root.annotations[root.selectedAnnotation]?.restore_source
                            onToggled:if(root.selectedAnnotation>=0){const next=root.annotations.slice();next[root.selectedAnnotation]=Object.assign({},next[root.selectedAnnotation],{restore_source:checked,clean:checked?false:!!next[root.selectedAnnotation].clean});root.annotations=next;root.dirty=true;root.revision++;autoSave.restart()}
                        }
                        ComboBox {
                            visible:root.selectedAnnotation>=0;Layout.fillWidth:true
                            model:["General","Speaker or tone","OCR mistake","Keep untranslated","Cleaning artifact","Sound effect","Layout issue"]
                            currentIndex:Math.max(0,model.indexOf(root.selectedAnnotation>=0?root.annotations[root.selectedAnnotation]?.issue_type||"General":"General"))
                            onActivated:{
                                if(root.selectedAnnotation<0)return
                                const next=root.annotations.slice()
                                next[root.selectedAnnotation]=Object.assign({},next[root.selectedAnnotation],{issue_type:currentText})
                                root.annotations=next;root.dirty=true;root.revision++;autoSave.restart()
                            }
                        }
                        Button {
                            visible:root.selectedAnnotation>=0;text:"Delete annotation"
                            onClicked:{root.annotations=root.annotations.filter((a,i)=>i!==root.selectedAnnotation);root.selectedAnnotation=-1;root.dirty=true;root.revision++;autoSave.restart()}
                        }
                        Label {visible:root.selectedBubble>=0 && !!root.workingBubbles[root.selectedBubble]?.source_text;text:"Source text";color:root.textMuted}
                        TextArea {
                            visible:root.selectedBubble>=0 && !!root.workingBubbles[root.selectedBubble]?.source_text
                            Layout.fillWidth:true;Layout.preferredHeight:60;readOnly:true
                            text:root.selectedBubble>=0?(root.workingBubbles[root.selectedBubble]?.source_text||""):""
                            wrapMode:TextEdit.Wrap;textFormat:Text.PlainText;color:root.textMuted
                        }
                        Label { visible:root.selectedBubble>=0;text:"Review note";color:root.textMuted }
                        TextArea {
                            id:annotationNote
                            visible:root.selectedAnnotation>=0;Layout.fillWidth:true;Layout.preferredHeight:90
                            placeholderText:"Describe the issue in this region"
                            text:root.selectedAnnotation>=0?(root.annotations[root.selectedAnnotation]?.note||""):""
                            wrapMode:TextEdit.Wrap
                            onTextChanged:if(activeFocus&&root.selectedAnnotation>=0){const next=root.annotations.slice();const a=next[root.selectedAnnotation];if(a.note!==text){next[root.selectedAnnotation]=Object.assign({},a,{note:text});root.annotations=next;root.dirty=true;root.revision++;autoSave.restart()}}
                        }
                        ComboBox {
                            visible:root.selectedBubble>=0;Layout.fillWidth:true
                            model:["General","Speaker or tone","OCR mistake","Keep untranslated","Cleaning artifact","Sound effect","Layout issue"]
                            currentIndex:Math.max(0,model.indexOf(root.selectedBubble>=0?root.workingBubbles[root.selectedBubble]?.issue_type||"General":"General"))
                            onActivated:{const b=root.workingBubbles[root.selectedBubble];if(b){b.issue_type=currentText;root.revision++;root.dirty=true;autoSave.restart()}}
                        }
                        TextArea {
                            id:bubbleNote
                            visible:root.selectedBubble>=0;Layout.fillWidth:true;Layout.preferredHeight:70
                            placeholderText:"Why does this need review?"
                            text:root.editNote;wrapMode:TextEdit.Wrap
                            onTextChanged:if(activeFocus&&root.editNote!==text){root.editNote=text;const b=root.workingBubbles[root.selectedBubble];if(b){b.note=text;root.revision++;root.dirty=true;autoSave.restart()}}
                        }
                        Button {
                            visible:root.dirty && !root.saving && root.draft<0
                            text:"Revert unsaved edits"
                            onClicked:{autoSave.stop();root.dirty=false;root.resetSelection();root.reloadPage()}
                        }
                        ColumnLayout {
                            visible:root.selectedBubble>=0
                            Layout.fillWidth:true
                            Label { text: "Translation"; color: root.textMuted }
                            TextArea {
                                id: input
                                Layout.fillWidth: true; Layout.preferredHeight: 130
                                enabled: root.selectedBubble >= 0
                                text: root.editText; wrapMode: TextEdit.Wrap
                                onTextChanged: if (activeFocus && root.editText!==text){ root.editText=text;root.commitBubble() }
                            }
                            Label { text: "Text color"; color: root.textMuted }
                            RowLayout {
                                Button { text: "Black"; highlighted: root.editColor==="black"; onClicked: {root.editColor="black";root.commitBubble()} }
                                Button { text: "White"; highlighted: root.editColor==="white"; onClicked: {root.editColor="white";root.commitBubble()} }
                            }
                            Label { text: "Font size  " + Math.round(root.editFontSize) + " px"; color: root.textMuted }
                            Slider {
                                Layout.fillWidth: true; from: 8; to: 72; value: root.editFontSize
                                onMoved: {root.editFontSize=Math.round(value);root.commitBubble()}
                            }
                        }

                        Item { Layout.fillHeight: true }
                        Label { visible: root.selectedBubble >= 0 && !!root.workingBubbles[root.selectedBubble]?.flagged; text: root.selectedBubble >= 0 ? "Auto review · OCR " + Math.round(root.workingBubbles[root.selectedBubble].confidence*100)+"%  "+(root.workingBubbles[root.selectedBubble].auto_review||[]).join(" · ") : ""; color: "#efb451"; wrapMode: Text.WordWrap }
                        Label { text: backend.status || "Ready"; color: root.textMuted;Layout.fillWidth:true; wrapMode: Text.WordWrap }
                    }
                }
            }
        }
    }
}


