// Opt-in network test. Uses only a temporary models root.
#include "ocr_store.h"
#include <iostream>
int main(int argc,char **argv){
 QCoreApplication app(argc,argv);
 QTemporaryDir tmp;
 if(!tmp.isValid())return 1;
 OcrStore s;
 int phase=0;
 QString id=argc>1?argv[1]:"en";
 auto folder=tmp.path();
 if(id=="comic-detector-v4" && argc>2){
    const auto dest=folder+"/detection/detector-v4-s_int8.onnx";
    if(!QDir().mkpath(folder+"/detection") || !QFile::copy(argv[2],dest))return 7;
 }
 auto present=[&](){for(auto row:OcrStore::inventory(folder))if(row.toMap()["id"]==id)return row.toMap()["installed"].toBool();return false;};
 auto sentinel=folder+"/ocr/ppocr-v5-onnx/custom.onnx";
 s.progress=[](double){};
 s.finished=[&](QString err){
    if(!err.isEmpty()){qWarning()<<err;app.exit(2);return;}
    if(phase==2) {
       if(!present()){app.exit(5);return;}
       qInfo()<<id<<"repaired";
       phase=1;QTimer::singleShot(0,[&]{s.begin(folder,id,true);});return;
    }
    if(!phase){
       if(!present()){app.exit(3);return;}
       qInfo()<<id<<"installed and verified";
       QDir().mkpath(QFileInfo(sentinel).absolutePath());QFile f(sentinel);f.open(QIODevice::WriteOnly);f.write("ok");f.close();
       if(id=="en"){
           if(!QFile::remove(folder+"/ocr/ppocr-v5-onnx/ppocrv5_en_dict.txt")||present()){app.exit(6);return;}
           phase=2;QTimer::singleShot(0,[&]{s.begin(folder,id,false);});
       } else {
           phase=1;QTimer::singleShot(0,[&]{s.begin(folder,id,true);});
       }
    } else {
       if(present()||!QFile::exists(sentinel)){app.exit(4);return;}
       qInfo()<<id<<"removed; unrelated file retained";app.exit(0);
    }
 };
 QTimer::singleShot(0,[&]{s.begin(folder,id,false);});
 return app.exec();
}
