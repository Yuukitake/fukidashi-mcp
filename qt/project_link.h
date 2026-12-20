#pragma once
#include <QtCore/QtCore>

// A small, stable entry point. The atomic Rust manifest remains authoritative.
namespace ProjectLink {
inline QString resolve(const QString &path) {
    QFile file(path);
    if (!path.endsWith(".fuki", Qt::CaseInsensitive) || !file.open(QIODevice::ReadOnly)
        || file.size()>65536) return {};
    auto doc=QJsonDocument::fromJson(file.readAll()).object();
    if(doc["format"]!="fukidashi/1") return {};
    auto location=doc["project"].toString();
    if(location.isEmpty() || location.startsWith("//") || location.startsWith("\\"))return {};
    QFileInfo manifest(QFileInfo(path).dir(),location);
    if(manifest.fileName()!="project.json" || !manifest.isFile() || manifest.isSymLink())return {};
    return manifest.canonicalPath();
}
inline bool automatic(const QString &path){
    QFile f(path);
    return f.open(QIODevice::ReadOnly) && QJsonDocument::fromJson(f.read(65536)).object()["automatic"].toBool();
}
inline bool write(const QString &path,const QString &dir,bool autoJob) {
    if(QFileInfo(path).isSymLink())return false;
    if(QFileInfo::exists(path))return resolve(path)==dir;
    QSaveFile file(path);
    if(!file.open(QIODevice::WriteOnly))return false;
    auto relative=QFileInfo(path).dir().relativeFilePath(dir+"/project.json");
    auto data=QJsonDocument(QJsonObject{{"format","fukidashi/1"},{"project",relative},{"automatic",autoJob}}).toJson();
    return file.write(data)==data.size() && file.commit();
}
inline QString create(const QString &source,const QString &dir,bool autoJob) {
    auto title=QDir(source).dirName();
    if(title.isEmpty() || title.contains(':'))title="Chapter";
    const auto local=dir+"/"+title+".fuki";
    const bool fallback=write(local,dir,autoJob);
    for(int i=1;i<=100;++i){
        auto path=source+"/"+title+(i==1 ? QString() : QString(" (%1)").arg(i))+".fuki";
        if(QFileInfo::exists(path) && resolve(path)!=dir)continue;
        if(write(path,dir,autoJob))return path;
        break;
    }
    return fallback?local:QString();
}
}
