#pragma once
#include "ocr_catalog.h"
#include "translation_catalog.h"
#include <QtCore/QtCore>
#include <QtNetwork/QNetworkAccessManager>
#include <QtNetwork/QNetworkReply>
#include <functional>
#include <memory>

// Only paths from the compiled catalog are writable. No user API credentials
// or translation service cookies are shared with the model host.
class OcrStore : public QObject {
    QNetworkAccessManager net;
    QPointer<QNetworkReply> reply;
    std::unique_ptr<QTemporaryDir> staging;
    std::unique_ptr<QLockFile> lock;
    QString root;
    QJsonArray files;
    int index=0;
    qint64 total=0,done=0;
    bool removing=false;
    bool dataFailure=false;
    QSet<int> reused;
    QFile output;
    QCryptographicHash hash{QCryptographicHash::Sha256};
    static bool matchesCatalogFile(const QString &filePath,qint64 size,const QByteArray &digest) {
        QFileInfo info(filePath);
        if(!info.isFile()||info.isSymLink()||info.isJunction()||info.size()!=size)return false;
        QFile input(filePath);
        if(!input.open(QIODevice::ReadOnly))return false;
        QCryptographicHash existing(QCryptographicHash::Sha256);
        while(!input.atEnd())existing.addData(input.read(1024*1024));
        return existing.result().toHex()==digest;
    }
    QString path(int n) const {return root+"/"+files[n].toObject()["path"].toString();}
    QString temp(int n) const {return staging->filePath(QString::number(n));}
    bool safe(const QString &p) const {
        QFileInfo file(p);
        if(file.isSymLink() || (file.exists()&&!file.isFile()))return false;
        auto dir=file.absoluteDir();
        while(dir.absolutePath()!=root){
            QFileInfo parent(dir.absolutePath());
            if(parent.isSymLink() || parent.isJunction() || parent.absolutePath()==dir.absolutePath())return false;
            dir=QDir(parent.absolutePath());
        }
        return true;
    }
    void finish(const QString &error={}){
        output.close();
        reply=nullptr;
        staging.reset();
        lock.reset();
        finished(error);
    }
    void publish(){
        // Stage on the same volume. Restore the original set if any rename fails.
        QList<QPair<QString,QString>> moved;
        auto move=[&](QString src,QString dest){
            if(!QFile::rename(src,dest))return false;
            moved.prepend({dest,src});
            return true;
        };
        for(int i=0;i<files.size();i++){
            if(!removing&&reused.contains(i))continue;
            QString target=path(i);
            if(!safe(target) ||
               (QFile::exists(target) && !(removing ? matchesCatalogFile(i) : previousVersion(i))) ||
               (QFile::exists(target)&&!move(target,temp(i)+".old")) ||
               (!removing&&!move(temp(i),target))){
                bool restored=true;
                for(const auto &p:moved)if(!QFile::rename(p.first,p.second))restored=false;
                if(!restored)staging->setAutoRemove(false);
                finish(restored ? "Could not change "+target+" · close apps using this model"
                                : "Restore files from "+staging->path());
                return;
            }
        }
        finish();
    }
    bool consume(){
        auto bytes=reply->readAll();
        if(output.size()+bytes.size()>files[index].toObject()["size"].toInteger() ||
           output.write(bytes)!=bytes.size())return false;
        hash.addData(bytes);
        progress(double(done+output.size())/total);
        return true;
    }
    bool matchesCatalogFile(int n) const {
        const auto entry=files[n].toObject();
        return matchesCatalogFile(path(n),entry["size"].toInteger(),entry["sha256"].toString().toLatin1());
    }
    bool previousVersion(int n) const {
        const auto entry=files[n].toObject();
        const auto digest=entry["previousSha256"].toString().toLatin1();
        return digest.size()==64 && matchesCatalogFile(path(n),entry["previousSize"].toInteger(),digest);
    }
    void next(){
        while(index<files.size()&&reused.contains(index))index++;
        if(index==files.size()){publish();return;}
        auto entry=files[index].toObject();
        output.setFileName(temp(index));
        if(!output.open(QIODevice::WriteOnly)){finish(output.errorString());return;}
        hash.reset();
        QNetworkRequest req{QUrl(entry["url"].toString())};
        req.setTransferTimeout(60000);
        req.setAttribute(QNetworkRequest::RedirectPolicyAttribute,QNetworkRequest::NoLessSafeRedirectPolicy);
        req.setRawHeader("User-Agent","Fukidashi-Desktop/0.3.0");
        reply=net.get(req);
        reply->setReadBufferSize(1024*1024);
        connect(reply,&QIODevice::readyRead,this,[this]{
            if(reply && !consume()){dataFailure=true;reply->abort();}
        });
        connect(reply,&QNetworkReply::finished,this,[this]{
            auto r=reply.data();
            r->deleteLater();
            if(r->error()!=QNetworkReply::NoError){
                finish(dataFailure?"Downloaded data exceeded the expected size or could not be written":
                       r->error()==QNetworkReply::OperationCanceledError?"Download stopped":r->errorString());return;
            }
            auto entry=files[index].toObject();
            if(!consume()||!output.flush()||output.size()!=entry["size"].toInteger()||
               hash.result().toHex()!=entry["sha256"].toString().toLatin1()){
                finish("Download or checksum failed: "+QFileInfo(path(index)).fileName());return;
            }
            done+=output.size();output.close();reply=nullptr;index++;next();
        });
    }
public:
    std::function<void(double)> progress;
    std::function<void(QString)> finished;
    static QJsonArray catalog(){
        auto packs=QJsonDocument::fromJson(ocrCatalog).array();
        const auto translators=QJsonDocument::fromJson(translationCatalog).array();
        for(const auto &pack:translators)packs.append(pack);
        return packs;
    }
    static QVariantList inventory(const QString &folder){
        QVariantList rows;
        QSet<QString> known;
        for(auto item:catalog()){
            auto p=item.toObject();
            qint64 bytes=0;
            int found=0,matched=0;
            auto list=p["files"].toArray();
            for(auto x:list){
                auto f=x.toObject();
                QFileInfo fi(folder+"/"+f["path"].toString());
                known.insert(fi.absoluteFilePath());bytes+=f["size"].toInteger();
                if(fi.isFile()&&!fi.isSymLink()){found++;if(matchesCatalogFile(fi.absoluteFilePath(),f["size"].toInteger(),f["sha256"].toString().toLatin1()))matched++;}
            }
            rows<<QVariant(QVariantMap{{"id",p["id"].toString()},{"name",p["name"].toString()},
                {"category",p["category"].toString("OCR")},{"description",p["description"].toString()},{"present",found>0},{"installed",matched==list.size()},
                {"size",QString::number(bytes/1048576.,'f',1)+" MiB"},{"count",list.size()}});
        }
        QDirIterator it(folder,{"*.onnx"},QDir::Files,QDirIterator::Subdirectories);
        while(it.hasNext()){
            QFileInfo f(it.next());if(known.contains(f.absoluteFilePath()))continue;
            QString portablePath=QDir::fromNativeSeparators(f.filePath());
            if(portablePath.contains("/custom_ocr/"))continue;
            QString category=portablePath.contains("/inpainting/")?"Inpainting":portablePath.contains("/detection/")?"Detection":"Other";
            rows<<QVariant(QVariantMap{{"id",""},{"category",category},{"name",f.completeBaseName()},{"description","Local model · managed separately"},
              {"present",true},{"installed",true},{"size",QString::number(f.size()/1048576.,'f',1)+" MiB"}});
        }
        return rows;
    }
    void stop(){if(reply)reply->abort();}
    void begin(QString folder,QString id,bool remove){
        if(lock)return;
        files={};
        for(auto x:catalog())if(x.toObject()["id"].toString()==id)files=x.toObject()["files"].toArray();
        if(files.isEmpty()||!QDir().mkpath(folder)){finish("Invalid model or directory");return;}
        root=QDir(folder).canonicalPath();
        if(root.isEmpty()){finish("Invalid model directory");return;}
        lock=std::make_unique<QLockFile>(root+"/.fukidashi-pack.lock");
        if(!lock->tryLock()){finish("Model directory is busy or read-only");return;}
        total=done=index=0;removing=remove;reused.clear();
        for(int i=0;i<files.size();++i){
            QString parent=QFileInfo(path(i)).absolutePath();
            if(!safe(path(i))||(!remove&&!QDir().mkpath(parent))){finish("Unsafe or unavailable path: "+path(i));return;}
            QFileInfo existing(path(i));
            if(existing.exists()) {
                if(!existing.isFile()||existing.isSymLink()){finish("Existing model path is not a regular file: "+path(i));return;}
                if(matchesCatalogFile(i)) {
                    if(!remove)reused.insert(i);
                } else if(remove || !previousVersion(i)) {
                    finish(remove?"Model differs from the managed catalog and was left unchanged: "+path(i):
                                  "Existing file differs from the catalog and was left unchanged: "+path(i));return;
                }
            }
            if(!reused.contains(i))total+=files[i].toObject()["size"].toInteger();
        }
        staging=std::make_unique<QTemporaryDir>(root+"/.ocr-XXXXXX");
        if(!staging->isValid()){finish(staging->errorString());return;}
        dataFailure=false;
        if(remove)publish();else next();
    }
};
