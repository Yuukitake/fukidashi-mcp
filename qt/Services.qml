import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

StackLayout {
    id: root
    currentIndex: 0
    property int service: -1
    property int slot: 0
    property int countKeys: 1
    property string active: ""
    property var chosen: []
    property var available: []
    property var aliases: ({})
    property var results: ({})
    property var queue: []
    property string running: ""
    property bool checking: !!running
    property string originalUrl: ""
    property string originalKey: ""
    property bool reveal: false

    function selectKey(i) {
        slot=i
        reveal=false
        originalKey=url.text.trim()===originalUrl && i<countKeys ? backend.revealKey(originalUrl,i) : ""
        secret.text=originalKey
        results={}
    }
    function edit(i,health) {
        service=i
        const s=i>=0 ? backend.apiServices[i] : null
        title.text=s?s.name:""
        originalUrl=s?s.endpoint:""
        url.text=originalUrl
        countKeys=s?s.slotsCount:1
        chosen=s?s.models.slice():[]
        available=chosen.slice()
        active=s?s.selected:""
        aliases=s?Object.assign({},s.aliases):{}
        const options=(s&&s.options)||{}
        timeout.currentIndex=Math.max(0,[90,30,60,120,180,300].indexOf(options.timeout||90))
        retries.currentIndex=options.retries===undefined?2:options.retries
        minimal.checked=!!options.minimal
        advanced.checked=false
        search.clear()
        selectKey(s && s.endpoint===backend.endpoint ? backend.keySlot : 0)
        currentIndex=health?2:1
    }
    function closeEditor(){
        secret.clear()
        originalKey=""
        reveal=false
        currentIndex=0
    }
    function add(id) {
        if(!id)return
        if(!chosen.includes(id))chosen=chosen.concat([id])
        active=id
    }
    function check(ids) {
        if(checking)return
        queue=ids.slice()
        next()
    }
    function next(){
        running=queue[0]||""
        queue=queue.slice(1)
        if(running)backend.checkHealth(url.text,secret.text,running)
    }
    Connections {
        target:backend
        function onModelsFetched(endpoint,ids) {
            if(endpoint.replace(/\/$/,"")===url.text.trim().replace(/\/$/,""))root.available=ids
        }
        function onHealthResult(id,ok,message) {
            if(root.running!==id)return
            let r=Object.assign({},root.results)
            r[id]=ok?"Healthy":message
            root.results=r
            root.next()
        }
    }
    component Action: Button {
        id: button
        property bool primary:false
        implicitHeight:34
        implicitWidth:Math.max(44,contentItem.implicitWidth+24)
        opacity:enabled?1:.42
        contentItem:Text {text:button.text;color:"#f4f5fa";font.pixelSize:13;verticalAlignment:Text.AlignVCenter;horizontalAlignment:Text.AlignHCenter}
        background:Rectangle {radius:6;color:button.primary?"#146fce":button.hovered?"#40434b":"#303137";border.color:button.primary?"#419cff":"#4a4b53"}
    }
    component Field: TextField {
        implicitHeight:36;Layout.fillWidth:true;Layout.minimumWidth:50
        color:"white";selectByMouse:true;leftPadding:10
        background:Rectangle{color:"#2a2b31";radius:6;border.color:parent.activeFocus?"#238aff":"#454650"}
    }
    component Heading: Label {font.pixelSize:17;font.bold:true;color:"#f4f4fa"}
    component Muted: Label {color:"#acafbc";font.pixelSize:13;elide:Text.ElideRight;Layout.fillWidth:true;textFormat:Text.PlainText}
    component KeyPicker: DarkCombo {
        Layout.preferredWidth:110
        model:Array.from({length:Math.max(root.slot+1,root.countKeys)},(_,i)=>"Key "+(i+1))
        currentIndex:root.slot
        onActivated:root.selectKey(currentIndex)
    }
    ColumnLayout {
        spacing:14
        RowLayout {
            Heading{text:"API services"}
            Item{Layout.fillWidth:true}
            Action{text:"+ Add service";primary:true;onClicked:root.edit(-1,false)}
        }
        Muted{text:"Select a service for translation. Health checks run only when requested."}
        ListView {
            Layout.fillWidth:true;Layout.fillHeight:true;clip:true;spacing:9
            model:backend.apiServices
            delegate:Rectangle {
                id: serviceRow
                required property int index
                required property var modelData
                width:ListView.view.width; height:104;radius:9;color:"#25262b"
                border.color:modelData.endpoint===backend.endpoint?"#316ca9":"#3c3e46"
                RowLayout {
                    anchors.fill:parent;anchors.margins:15;spacing:8
                    ColumnLayout {
                        Layout.fillWidth:true;Layout.minimumWidth:90
                        Label {text:serviceRow.modelData.name;elide:Text.ElideRight;Layout.fillWidth:true;font.bold:true;textFormat:Text.PlainText}
                        Muted{text:serviceRow.modelData.endpoint}
                        Muted{text:serviceRow.modelData.models.length+" models  ·  "+(serviceRow.modelData.keySaved?"Key saved":serviceRow.modelData.endpoint===backend.endpoint&&backend.keyConfigured?"Session key":"No saved key")}
                    }
                    Action{text:serviceRow.modelData.endpoint===backend.endpoint?"Active":"Use";enabled:serviceRow.modelData.enabled && serviceRow.modelData.endpoint!==backend.endpoint;onClicked:backend.useService(serviceRow.index,0)}
                    Action{text:"Health Check";onClicked:root.edit(serviceRow.index,true)}
                    Switch {checked:serviceRow.modelData.enabled;onClicked:backend.setServiceEnabled(serviceRow.index,checked)}
                    Action{text:"Edit";onClicked:root.edit(serviceRow.index,false)}
                    Action{text:"Delete";enabled:backend.apiServices.length>1;onClicked:{root.service=serviceRow.index;remove.open()}}
                }
            }
        }
        Dialog {id:remove;modal:true;anchors.centerIn:parent;title:"Delete service and its saved keys?";standardButtons:Dialog.Yes|Dialog.No;onAccepted:backend.removeService(root.service)}
    }
    ColumnLayout {
        spacing:11
        Heading{text:root.service<0?"Add service":"Edit service"}
        RowLayout {
            Field{id:title;placeholderText:"Service name";Layout.preferredWidth:155}
            Field{id:url;placeholderText:"https://provider.example/v1";Layout.preferredWidth:410
                onTextEdited:{root.countKeys=1;root.slot=0;root.originalKey="";secret.clear();root.reveal=false;root.available=[]}}
        }
        RowLayout {
            KeyPicker{}
            Field{id:secret;placeholderText:"API key";echoMode:root.reveal?TextInput.Normal:TextInput.Password}
            Action{text:root.reveal?"Hide":"Show key";onClicked:root.reveal=!root.reveal}
            Action{text:"+ Key";enabled:root.slot<root.countKeys && root.service>=0 && url.text===root.originalUrl;onClicked:root.selectKey(root.countKeys)}
            Action{text:"Delete key";enabled:!!root.originalKey;onClicked:forget.open()}
        }
        Dialog{id:forget;modal:true;anchors.centerIn:parent;title:"Delete this saved API key?";standardButtons:Dialog.Yes|Dialog.No;onAccepted:{if(backend.deleteKey(root.originalUrl,root.slot))root.selectKey(root.slot)}}
        Muted{text:backend.secureStorage?"Windows encrypts each saved key. Save to make this key active.":"Session storage only. Save to make this key active."}
        RowLayout {
            Action{id:advanced;checkable:true;text:checked?"− Connection settings":"+ Connection settings"}
            Label{visible:advanced.checked;text:"Timeout"}
            DarkCombo{id:timeout;visible:advanced.checked;Layout.preferredWidth:84;model:["90 s","30 s","60 s","120 s","180 s","300 s"]}
            Label{visible:advanced.checked;text:"Retries"}
            DarkCombo{id:retries;visible:advanced.checked;Layout.preferredWidth:62;model:["0","1","2","3"]}
            CheckBox{id:minimal;visible:advanced.checked;text:"Minimal API fields";ToolTip.visible:hovered;ToolTip.text:"Omit temperature and reasoning options for compatibility."}
        }
        RowLayout {
            Heading{text:"Models"}
            Muted{text:root.chosen.length+" selected"}
            Action{text:"Fetch Models";onClicked:backend.fetchModels(url.text,secret.text)}
        }
        Field{id:search;placeholderText:"Search models or press Enter to add a model ID";onAccepted:{root.add(text.trim());clear()}}
        RowLayout {
            Layout.fillHeight:true;spacing:10
            Repeater {
                model:2
                Rectangle {
                    id:panel
                    required property int index
                    Layout.fillWidth:true;Layout.preferredWidth:index?380:270;Layout.fillHeight:true
                    color:"#24252a";border.color:"#41434c";radius:7
                    ListView {
                        anchors.fill:parent;anchors.margins:6;clip:true
                        model:(panel.index?root.chosen:root.available).filter(v=>v.toLowerCase().includes(search.text.toLowerCase()))
                        ScrollBar.vertical:ScrollBar{}
                        delegate:RowLayout {
                            id:line
                            required property string modelData
                            width:ListView.view.width-8;height:43
                            ItemDelegate {
                                Layout.fillWidth:true;Layout.minimumWidth:75
                                contentItem:Label{text:line.modelData;color:line.modelData===root.active?"#57aaff":"white";elide:Text.ElideRight;textFormat:Text.PlainText}
                                onClicked:root.add(line.modelData)
                            }
                            Field{visible:!!panel.index;Layout.preferredWidth:100;Layout.maximumWidth:146;placeholderText:"Alias";text:root.aliases[line.modelData]||""
                                onTextEdited:{let a=Object.assign({},root.aliases);a[line.modelData]=text;root.aliases=a}}
                            Action{text:panel.index?"×":"+";onClicked:{
                                if(!panel.index)root.add(line.modelData)
                                else {root.chosen=root.chosen.filter(v=>v!==line.modelData);if(root.active===line.modelData)root.active=root.chosen[0]||""}
                            }}
                        }
                    }
                }
            }
        }
        RowLayout{
            Muted{text:"Active · "+root.active}
            Action{text:"Cancel";onClicked:root.closeEditor()}
            Action{text:"Save";primary:true;enabled:!!title.text.trim() && !!root.active && !backend.busy && (root.slot<root.countKeys || !!secret.text.trim())
                onClicked:if(backend.saveApi(title.text,url.text,secret.text,root.active,root.chosen,root.aliases,root.slot,
                    {timeout:[90,30,60,120,180,300][timeout.currentIndex],retries:retries.currentIndex,minimal:minimal.checked}))root.closeEditor()}
        }
    }
    ColumnLayout {
        spacing:12
        RowLayout {
            Heading{text:"Model Health Check"}
            Muted{text:title.text}
            KeyPicker{enabled:!root.checking}
        }
        Field{id:filter;placeholderText:"Search by model ID or alias"}
        Muted{text:"Sends “hi” once per checked model. Your provider may charge for these requests."}
        Muted{text:Object.keys(root.results).length+" checked  ·  "+Object.values(root.results).filter(x=>x==="Healthy").length+" healthy  ·  "+Object.values(root.results).filter(x=>x!=="Healthy").length+" failed"}
        ListView {
            Layout.fillWidth:true;Layout.fillHeight:true;clip:true
            model:root.chosen.filter(v=>(v+" "+(root.aliases[v]||"")).toLowerCase().includes(filter.text.toLowerCase()))
            delegate:RowLayout {
                id:healthRow
                required property string modelData
                width:ListView.view.width;height:52
                Label{text:healthRow.modelData;Layout.fillWidth:true;elide:Text.ElideRight;textFormat:Text.PlainText}
                Muted{text:root.running===healthRow.modelData?"Checking…":root.results[healthRow.modelData]||"Not checked";color:text==="Healthy"?"#69dd98":"#b8bdc8"}
                Action{text:"Check";enabled:!root.checking;onClicked:root.check([healthRow.modelData])}
            }
        }
        RowLayout {
            Item{Layout.fillWidth:true}
            Action{text:root.checking?"Stop after current":"Close";onClicked:{if(root.checking)root.queue=[];else root.closeEditor()}}
            Action{text:"Check All Models";enabled:!root.checking&&root.chosen.length>0;primary:true;onClicked:root.check(root.chosen)}
        }
    }
    onVisibleChanged:if(!visible){queue=[];reveal=false}
}
