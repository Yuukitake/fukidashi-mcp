import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Window

ApplicationWindow {
 id: app
 visible: true
 width: 1120; height: 704; minimumWidth: 940; minimumHeight: 600
 title: "Fukidashi"
 color: "#1d1d20"
 font.family: Qt.platform.os==="windows"?"Segoe UI":"Liberation Sans"
 font.pixelSize: 14
 palette.window: "#222225"; palette.windowText: "#f1f1f2"; palette.text: "#eeeeef"
 palette.base: "#303034"; palette.button: "#343438"; palette.buttonText: "#eeeeef"
 palette.highlight: "#157fed"; palette.highlightedText: "white"; palette.placeholderText:"#96969f"
 readonly property var serviceAliases: (backend.apiServices.find(s=>s.endpoint===backend.endpoint)||{}).aliases||({})
 property int section: 0
 property bool editing: false
 property string notice: ""
 property var chosen: backend.lineup.slice()
 property string activeModel: backend.model
 property string modelCategory: "OCR"
 readonly property var aliases: ({"en":"tiếng anh","ja":"tiếng nhật 日本語","zh":"tiếng trung 中文","korean":"tiếng hàn 한국어","latin":"tiếng ý pháp tây ban nha bồ đào nha đức français español italiano português","baberu":"nhật anh trung"})
 readonly property var langs:["Tiếng Việt","English","日本語 (Japanese)","中文 (Chinese)","한국어 (Korean)","Español","Français","Italiano","Português","Deutsch"]
 readonly property var targets:["Vietnamese","English","Japanese","Chinese","Korean","Spanish","French","Italian","Portuguese","German"]
 readonly property string grey:"#acacb5"
 readonly property string edge:"#424246"
 readonly property string blue:"#208cff"
 Connections {target:backend
   function onProjectOpened(){app.editing=true}
   function onNetworkMessage(message){app.notice=message; timer.restart()}
 }
 Timer{id:timer;interval:5000;onTriggered:app.notice=""}
 component Card: Rectangle {color:"#262629"; border.color:app.edge; radius:10; Layout.fillWidth:true}
 component Title: Label {font.pixelSize:19;font.weight:Font.DemiBold;color:"#f2f2f4"}
 component Hint: Label {color:app.grey;font.pixelSize:13;elide:Text.ElideMiddle}
 component Btn: Button {
   id:btn;property bool primary:false
   implicitHeight:34;implicitWidth:Math.max(58,contentItem.implicitWidth+28)
   opacity:enabled?1:.45
   background:Rectangle{radius:7;border.color:btn.primary?"#3295ff":"#505054";gradient:Gradient{
     GradientStop{position:0;color:btn.primary?(btn.hovered?"#42a4ff":"#228fff"):(btn.hovered?"#505055":"#37373b")}
     GradientStop{position:1;color:btn.primary?"#106ccc":"#2c2c30"}}}
   contentItem:Text{text:btn.text;color:"white";font.pixelSize:14;horizontalAlignment:Text.AlignHCenter;verticalAlignment:Text.AlignVCenter}
 }
 component Field: TextField {id:f;Layout.fillWidth:true;Layout.minimumWidth:55;implicitHeight:34;leftPadding:11;selectByMouse:true;color:"white";background:Rectangle{color:"#303034";radius:6;border.color:f.activeFocus?app.blue:app.edge}}
 component SymbolIcon:Canvas{
   id:ico
   property int kind
   property color tint:app.grey
   onTintChanged: requestPaint()
   onPaint:{
    let p=getContext("2d")
    p.reset();p.scale(width/24,height/24);p.lineWidth=1.55;p.strokeStyle=tint;p.lineCap="round";p.lineJoin="round"
    function line(a){p.beginPath();p.moveTo(a[0],a[1]);for(let i=2;i<a.length;i+=2)p.lineTo(a[i],a[i+1]);p.stroke()}
    function ring(x,y,r){p.beginPath();p.arc(x,y,r,0,2*Math.PI);p.stroke()}
    switch(kind){
     case 0:line([2,6,15,6]);line([8,3,8,6]);line([12,6,10,11,7,14,3,17]);line([5,9,11,15]);line([11,21,16,10,21,21]);line([13,17,19,17]);break
     case 1:line([9,17,6,21,6,17,3,17,3,4,21,4,21,17,13,17]);line([9,13,16,7]);break
     case 2:for(let i=0;i<3;i++){let y=5+i*7,x=i===1?16:8;line([3,y,x-2,y]);line([x+2,y,21,y]);ring(x,y,2)}break
     case 3:p.beginPath();p.arc(12,12,8,-.7,4.9);p.stroke();line([20,3,20,8,15,8]);break
     case 4:p.strokeRect(5,5,14,14);p.strokeRect(9,9,6,6);for(let x of [8,12,16]){line([x,2,x,5]);line([x,19,x,22]);line([2,x,5,x]);line([19,x,22,x])}break
     case 5:ring(12,12,9);line([3,12,21,12]);p.beginPath();p.ellipse(8,3,8,18);p.stroke();break
     default:line([2,20,2,4,9,4,12,7,22,7,22,20,2,20]);line([2,10,22,10])
    }
   }
 }
 component Nav: ItemDelegate {
   id:nav;property int idx;property string glyph
   Layout.fillWidth:true;implicitHeight:39
   background:Rectangle{radius:7;color:app.section===nav.idx?"#404044":nav.hovered?"#303033":"transparent"}
   contentItem:RowLayout{spacing:10
    SymbolIcon{kind:nav.idx;tint:app.section===nav.idx?"#74baff":app.grey;Layout.preferredWidth:19;Layout.preferredHeight:19}
    Label{text:nav.text;color:app.section===nav.idx?"white":"#d2d2d7";Layout.fillWidth:true}
   }
   onClicked:{app.section=idx;if(idx===1)library.enter()}
 }
 RowLayout {
  anchors.fill:parent; spacing:0;visible:!app.editing
  Rectangle { Layout.preferredWidth:214; Layout.fillHeight:true;color:"#242427"
   ColumnLayout{anchors.fill:parent;anchors.margins:15;spacing:5
    RowLayout{Layout.preferredHeight:41;spacing:10;Image{source:"../fukidashi.png";sourceSize.width:32;sourceSize.height:32} Title{text:"Fukidashi";font.pixelSize:17}}
    Item{Layout.preferredHeight:8}
    Nav{text:"Translate";idx:0;glyph:"文"}
    Nav{text:"QA Editor";idx:1;glyph:"▧"}
    Item{Layout.fillHeight:true}
    Hint{text:"SETTINGS";font.pixelSize:11;font.letterSpacing:1.3;Layout.leftMargin:11}
    Nav{text:"API & Models";idx:2;glyph:"☷"}
    Nav{text:"Updates";idx:3;glyph:"↻"}
    Nav{text:"Models";idx:4;glyph:"▣"}
    Nav{text:"Language";idx:5;glyph:"◎"}
    Nav{text:"Search cache";idx:6;glyph:"▤"}
   }
  }
  Rectangle{Layout.preferredWidth:1;Layout.fillHeight:true;color:"#101011"}
  ColumnLayout{Layout.fillWidth:true;Layout.fillHeight:true;spacing:0
   RowLayout{Layout.fillWidth:true;Layout.preferredHeight:63;Layout.leftMargin:26;Layout.rightMargin:24
    Title{text:["Translation","QA Editor","API & Models","Updates","Models","Language","Search cache"][app.section];font.pixelSize:17}
    Item{Layout.fillWidth:true}
    Btn{text:"Resume project…";visible:app.section===0;enabled:!backend.busy;onClicked:backend.resumePrevious(true)}
    Btn{text:app.section===1?"Browse .fuki…":"Open project…";enabled:!backend.busy;onClicked:app.section===1?backend.pickFuki():backend.openProject()}
   }
   Rectangle{color:"#343437";Layout.fillWidth:true;Layout.preferredHeight:1}
   StackLayout{currentIndex:app.section;Layout.fillWidth:true;Layout.fillHeight:true;Layout.margins:25
    ColumnLayout{spacing:20
     Card{Layout.preferredHeight:110
      RowLayout{anchors.fill:parent;anchors.margins:19;spacing:14
       SymbolIcon{kind:6;Layout.preferredWidth:28;Layout.preferredHeight:28}
       ColumnLayout{Layout.fillWidth:true;spacing:7
        Label{text:"Source Folder";font.weight:Font.DemiBold}
        Hint{text:backend.folder||"Select a folder of PNG, JPEG or WebP pages";Layout.fillWidth:true}
        RowLayout{Rectangle{width:8;height:8;radius:4;color:backend.imageCount?"#49c276":"#787880"}Hint{text:backend.imageCount+(backend.imageCount===1?" image ready":" images ready")}}
       }
       Btn{text:"Choose Folder…";enabled:!backend.busy;onClicked:backend.chooseFolder()}
      }
     }
     Card{Layout.preferredHeight:69
      RowLayout{anchors.fill:parent;anchors.margins:14;spacing:12
       Hint{text:"Active Model"}
       DarkCombo{Layout.fillWidth:true;Layout.minimumWidth:120;model:backend.lineup.map(id=>app.serviceAliases[id]||id);currentIndex:backend.lineup.indexOf(backend.model);onActivated:backend.setModel(backend.lineup[currentIndex])}
       Hint{text:"Target Language"}
       DarkCombo{Layout.preferredWidth:170;model:app.langs;currentIndex:app.targets.indexOf(backend.target);onActivated:backend.setTarget(app.targets[currentIndex])}
      }
     }
     RowLayout{spacing:11
      Btn{text:"Translate";primary:true;enabled:backend.imageCount>0&&!backend.busy;onClicked:backend.start(true)}
      Btn{text:"Manual Mode";enabled:backend.imageCount>0&&!backend.busy;onClicked:backend.start(false)}
      Btn{text:"Resume · "+backend.resumeLabel;visible:!!backend.resumeDir&&!backend.busy;primary:true;onClicked:backend.resumePrevious(false)
       ToolTip.visible:hovered;ToolTip.text:backend.resumeDir}
      Btn{text:"Stop";visible:backend.busy&&!backend.packId;onClicked:backend.cancel()}
     }
     Rectangle{Layout.fillWidth:true;Layout.preferredHeight:1;color:app.edge}
     Label{text:backend.status;Layout.fillWidth:true;wrapMode:Text.Wrap}
     Rectangle{Layout.fillWidth:true;height:8;radius:4;color:"#38383d";Rectangle{height:8;width:parent.width*backend.progress;radius:4;color:app.blue}}
     Item{Layout.fillHeight:true}
     RowLayout{
      Layout.fillWidth:true
      Label{text:"CPU threads"}
      DarkCombo{Layout.preferredWidth:144;enabled:!backend.busy
       model:["Auto ("+backend.cpuLimit+")"].concat(Array.from({length:backend.cpuLimit},(_,i)=>String(i+1)))
       currentIndex:backend.cpuThreads
       onActivated:backend.setPerformance(currentIndex,backend.keepWarm)
      }
      CheckBox{text:"Keep OCR loaded";enabled:!backend.busy;checked:backend.keepWarm
       onClicked:backend.setPerformance(backend.cpuThreads,checked)
       ToolTip.visible:hovered;ToolTip.text:"Reuse OCR sessions between pages. Uses more RAM."
      }
      Hint{text:"Sensitivity "+Math.round(detSensitivity.value)+"%"}
      Slider {
       id:detSensitivity;from:0;to:100;stepSize:1;value:backend.detectionSensitivity()
       Layout.preferredWidth:112;enabled:!backend.busy
       onMoved:backend.setDetectionSensitivity(Math.round(value))
       ToolTip.visible:hovered
       ToolTip.text:"Higher values detect fainter text and may include artwork. Default 50%."
      }
      Item{Layout.fillWidth:true}
      Hint{text:backend.keySaved?"Key saved locally":backend.keyConfigured?"Key in memory":"No API key";color:backend.keyConfigured?"#73d597":app.grey}
     }
    }
    ColumnLayout {
     id: library
     spacing: 15
     property bool scanning: false
     property bool stopped: false
     property int folders: 0
     property int reused: 0
     property int workers: 0
     property bool resumed: false
     property double lastCheck: 0
     property bool invalidated: false
     property string scope: ""
     property var paths: []
     property var drives: []
     property var excluded: []
     property string query: searchBox.text.trim().toLowerCase()
     ListModel { id: matches }
     function add(path) {
         if(path.toLowerCase().includes(query))
             matches.append({filePath:path, title:path.split(/[\\/]/).pop().slice(0,-5)})
     }
     onQueryChanged: {
         matches.clear()
         for(const path of paths) add(path)
     }
     function start() {
         if(scanning)return
         stopped=false;scanning=true;invalidated=false
         const enabledRoots=drives.filter(v=>!excluded.includes(v))
         scope=enabledRoots.length===drives.length?"All local drives":enabledRoots.join(", ")||"No drives selected"
         backend.findProjects()
     }
     function enter() {
         if(scanning)return
         drives=backend.projectDrives()
         excluded=backend.excludedDrives()
         if(!stopped && (invalidated || Date.now()-lastCheck>60000))start()
     }
     Connections {
         target:backend
         function onSearchBatch(batch,count,cached,workers,resumed) {
             library.folders=count;library.reused=cached
             library.workers=workers;library.resumed=resumed
             if(batch.length===library.paths.length && batch.every((s,i)=>library.paths[i]===s))return
             const position=files.contentY
             library.paths=batch.slice()
             matches.clear()
             for(const path of batch)library.add(path)
             files.contentY=Math.max(0,Math.min(position,files.contentHeight-files.height))
         }
         function onSearchProgress(count,cached){library.folders=count;library.reused=cached}
         function onSearchDone(){library.scanning=false;library.lastCheck=Date.now()}
         function onLinkSaved(){library.invalidated=true}
     }
     RowLayout {
         spacing: 10
         Title{text:"Projects"}
         Item{Layout.fillWidth:true}
         Btn {
             text:"Drives…"
             onClicked:driveOptions.open()
             Popup {
                 id:driveOptions
                 y:parent.height+5
                 x:parent.width-width
                 width:290
                 padding:14
                 background: Rectangle {color:"#29292d";radius:8;border.color:app.edge}
                 contentItem:ColumnLayout {
                     Label{text:"Scan these drives";font.weight:Font.DemiBold}
                     ListView {
                         Layout.fillWidth:true
                         Layout.preferredHeight:Math.min(290,contentHeight)
                         clip:true
                         model:library.drives
                         delegate:CheckBox {
                             required property string modelData
                             width:ListView.view.width
                             text:modelData
                             checked:!library.excluded.includes(modelData)
                             onToggled:{
                                 const next=library.excluded.filter(v=>v!==modelData)
                                 if(!checked)next.push(modelData)
                                 library.excluded=next
                                 backend.setExcludedDrives(next)
                                 library.invalidated=true
                             }
                         }
                         ScrollBar.vertical:ScrollBar{}
                     }
                     Hint{text:"Applies to the next scan."}
                 }
             }
         }
         Btn {
             primary: !library.scanning
             enabled: !library.scanning || !library.stopped
             text:library.scanning?(library.stopped?"Pausing…":"Pause"):library.stopped?"Resume":"Refresh"
             onClicked:{
                 if(library.scanning){library.stopped=true;backend.stopSearch()}
                 else library.start()
             }
         }
     }
     Field {
         id:searchBox
         placeholderText:"Search .fuki files by name or folder"
         onAccepted:if(matches.count===1 && !backend.busy)backend.openFuki(matches.get(0).filePath)
     }
     RowLayout {
         Hint {
             Layout.fillWidth:true
             text:(library.scanning?(library.resumed?"Resuming":"Checking"):library.stopped?"Paused":"Results")+"  ·  "+
                  library.scope+"  ·  "+library.folders.toLocaleString(Qt.locale(),"f",0)+" folders  ·  "+library.reused.toLocaleString(Qt.locale(),"f",0)+" cached"
         }
         Label{text:matches.count+(matches.count===1?" project":" projects"); color:"#c6c7cc"}
     }
     Card {
         Layout.fillHeight:true
         ListView {
             id: files
             anchors.fill:parent;anchors.margins:6;clip:true
             model:matches
             ScrollBar.vertical:ScrollBar{}
             delegate: ItemDelegate {
                 required property string title
                 required property string filePath
                 width:files.width-10;height:68
                 enabled:!backend.busy
                 background:Rectangle{radius:6;color:parent.hovered||parent.activeFocus?"#313c4a":"transparent"}
                 contentItem:RowLayout {
                     spacing:14
                     SymbolIcon {kind:6;tint:"#82bcff";Layout.preferredWidth:22;Layout.preferredHeight:22}
                     ColumnLayout {
                         spacing:4
                         Label {text:title;textFormat:Text.PlainText;elide:Text.ElideRight;Layout.fillWidth:true;font.weight:Font.DemiBold}
                         Hint {text:filePath;textFormat:Text.PlainText;Layout.fillWidth:true}
                     }
                     Label{text:"Open  ›";color:"#83bcff";Layout.rightMargin:6}
                 }
                 onClicked:backend.openFuki(filePath)
             }
         }
         ColumnLayout {
             anchors.centerIn:parent;visible:!matches.count;spacing:10
             Title{Layout.alignment:Qt.AlignHCenter;text:library.scanning?"Looking for projects…":library.query?"No matching files":"No projects found"}
             Hint{Layout.alignment:Qt.AlignHCenter;text:library.query?"Try a shorter name or folder.":"You can also browse for a .fuki file."}
         }
     }
     Hint {Layout.fillWidth:true;text:library.scanning?library.workers+" workers  ·  You can open a project while the index updates.":"Refresh checks for changes. Manage the local index in Settings → Search cache."}
    }
    Services{enabled:!backend.busy}
    ColumnLayout{spacing:18;Item{Layout.fillHeight:true}
     Image{source:"../fukidashi.png";sourceSize.width:85;sourceSize.height:85;Layout.alignment:Qt.AlignHCenter}
     Title{text:"Fukidashi v"+backend.version;Layout.alignment:Qt.AlignHCenter}
     Hint{text:backend.updateStatus||"Check published releases on GitHub";Layout.alignment:Qt.AlignHCenter}
     Rectangle{visible:backend.updateBusy;Layout.alignment:Qt.AlignHCenter;width:280;height:8;radius:4;color:"#38383d";Rectangle{height:8;width:parent.width*backend.updateProgress;radius:4;color:app.blue}}
     RowLayout{Layout.alignment:Qt.AlignHCenter;spacing:8
      Btn{visible:backend.updateAvailable&&!backend.updateBusy;text:"Update to "+backend.latestVersion;primary:true;onClicked:backend.installUpdate()}
      Btn{visible:backend.updateBusy;text:"Cancel";onClicked:backend.cancelUpdate()}
      Btn{visible:!backend.updateBusy;text:"Check for Updates";primary:!backend.updateAvailable;onClicked:backend.checkUpdates()}
      Btn{text:"Releases";onClicked:backend.openReleases()}
     }
     Item{Layout.fillHeight:true}
    }
    ColumnLayout{spacing:12
     RowLayout{
      Repeater{model:["OCR","Segment","Detection","Inpainting","Translation","Other"]
       delegate:Btn{required property string modelData;text:modelData==="Other"?"QA / Other":modelData;primary:app.modelCategory===modelData;onClicked:app.modelCategory=modelData}
      }
      Item{Layout.fillWidth:true}
      }
     RowLayout{ Hint{text:app.modelCategory;Layout.fillWidth:true}
      Btn{text:"Add custom OCR model…";visible:app.modelCategory==="OCR";enabled:!backend.busy;onClicked:backend.addCustomModel()}
      Btn{text:"Choose folder…";enabled:!backend.busy;onClicked:backend.selectModels()}
      Btn{text:"Open folder";onClicked:backend.openModels()}
      Btn{text:"Refresh";enabled:!backend.busy;onClicked:backend.rescan()}
     }
     Hint{
      visible:app.modelCategory==="Translation"
      Layout.fillWidth:true
      wrapMode:Text.WordWrap
      text:"GGUF files download to the translation subfolder. Serve a model through llama.cpp and add its endpoint in API & Models."
     }
     Field{id:search;placeholderText:"Search by language or model name"}
     ListView{
      id:packList
      Layout.fillWidth:true;Layout.fillHeight:true;clip:true;spacing:9
      model:backend.onnxModels.filter(v=>v.category===app.modelCategory&&(v.name+" "+v.description+" "+(app.aliases[v.id]||"")).toLowerCase().includes(search.text.toLowerCase()))
      ScrollBar.vertical: ScrollBar{policy:ScrollBar.AsNeeded}
      delegate:Rectangle{
       required property var modelData
       property bool loading:backend.packId!=="" && backend.packId===modelData.id
       width:ListView.view.width-12;height:88;color:"#262629";radius:9;border.color:loading?app.blue:app.edge
       RowLayout{anchors.fill:parent;anchors.margins:14;spacing:12
        Rectangle{width:9;height:9;radius:5;color:loading?app.blue:modelData.installed?"#5cd284":modelData.present?"#efb451":"#777780"}
        ColumnLayout{Layout.fillWidth:true;spacing:4
         Label{text:modelData.name;font.weight:Font.DemiBold;elide:Text.ElideRight;Layout.fillWidth:true}
         Hint{text:modelData.description;Layout.fillWidth:true;elide:Text.ElideRight}
         Hint{text:(loading?"Downloading "+Math.round(backend.packProgress*100)+"%":modelData.installed?"Installed":modelData.present?"Incomplete":"Not installed")+"  ·  "+modelData.size;Layout.fillWidth:true}
        }
        Btn{visible:loading;text:"Cancel";onClicked:backend.stopDownload()}
        Btn{visible:!!modelData.id&&!modelData.custom&&!loading&&!modelData.installed;enabled:!backend.busy;primary:true;text:modelData.present?"Repair":"Download";onClicked:backend.manageModel(modelData.id,true)}
        Btn{visible:!!modelData.id&&!loading&&modelData.present;enabled:!backend.busy;text:"Delete";onClicked:backend.manageModel(modelData.id,false)}
       }
       Rectangle{visible:loading;anchors.bottom:parent.bottom;height:3;width:parent.width*backend.packProgress;radius:2;color:app.blue}
      }
     }
     Hint{text:backend.onnxModels.filter(v=>v.id&&v.category===app.modelCategory&&v.installed).length+" of "+backend.onnxModels.filter(v=>v.id&&v.category===app.modelCategory).length+" "+app.modelCategory+" models installed";Layout.fillWidth:true}
    }
    ColumnLayout{spacing:13;Title{text:"Translation Language";font.pixelSize:16}
     DarkCombo{Layout.fillWidth:true;model:app.langs;currentIndex:app.targets.indexOf(backend.target);onActivated:backend.setTarget(app.targets[currentIndex])}
     Item{Layout.fillHeight:true}
    }
    ColumnLayout {
     spacing:16
     Title{text:"Project index"}
     Card {
      Layout.preferredHeight:128
      RowLayout {
       anchors.fill:parent;anchors.margins:20;spacing:16
       ColumnLayout {
        Layout.fillWidth:true
        Label{text:"QA Editor";font.weight:Font.DemiBold}
        Label{Layout.fillWidth:true;wrapMode:Text.Wrap;color:app.grey
         text:"Clear cached paths, recent results and scan progress. Your projects, images, models and API settings stay in place."}
       }
       Btn {
        text:library.scanning?"Pause scan":"Clear cache"
        enabled:!library.scanning || !library.stopped
        onClicked:{
         if(library.scanning){library.stopped=true;backend.stopSearch();return}
         if(backend.clearProjectCache()){
          library.paths=[];matches.clear();library.folders=0;library.reused=0
          library.stopped=false;library.lastCheck=0;searchBox.clear()
          app.notice="Search cache cleared"
         } else app.notice="Cache is in use or could not be cleared"
         timer.restart()
        }
       }
      }
     }
     Item{Layout.fillHeight:true}
    }
   }
  }
 }
 function pick(name){if(!chosen.includes(name))chosen=chosen.concat([name]);activeModel=name}
 onClosing: function(event) {
   if(editor.item && (editor.item.dirty || editor.item.saving)){
     event.accepted=false
     app.notice="Wait for the page to save or revert unsaved edits before closing."
     timer.restart()
     if(!editor.item.saving)editor.item.save(-1)
   }
 }
 Loader{id:editor;anchors.fill:parent;active:app.editing;source:"Editor.qml";onLoaded:item.back.connect(function(){app.editing=false})}
 Rectangle{anchors.bottom:parent.bottom;anchors.horizontalCenter:parent.horizontalCenter;anchors.bottomMargin:20;visible:!!app.notice;width:Math.min(parent.width-50,msg.implicitWidth+34);height:msg.height+22;color:"#38383d";border.color:"#56565e";radius:8
  Label{id:msg;anchors.centerIn:parent;width:parent.width-30;text:app.notice;wrapMode:Text.Wrap;textFormat:Text.PlainText}
 }
}
