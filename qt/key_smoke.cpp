#include "key_store.h"
#include <cstdio>
int main(int argc,char** argv){
    QCoreApplication app(argc,argv);
    QTemporaryDir profile;
    if(!profile.isValid())return 1;
    const QString a="https://example.invalid/v1",b="https://other.invalid/v1";
    QString key=QUuid::createUuid().toString(), restored;
    {
        KeyStore first;
        if(!first.open(profile.path()))return 2;
        if(!first.save(a,key))return 3;
    }
    QFile file(profile.filePath("credentials.sqlite"));
    if(!file.open(QIODevice::ReadOnly)||file.readAll().contains(key.toUtf8()))return 4;
    KeyStore next;
    if(!next.open(profile.path())||!next.read(a,restored)||restored!=key)return 5;
    if(!next.read(b,restored)||!restored.isEmpty())return 6;
    if(!next.save(b,"second")||!next.forget(a)||!next.read(a,restored)||!restored.isEmpty())return 7;
    if(!next.read(b,restored)||restored!="second")return 8;
    puts("PASS encrypted storage, reopen, endpoint isolation and deletion");
    return 0;
}
