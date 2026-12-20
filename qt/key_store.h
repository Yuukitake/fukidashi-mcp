#pragma once
#include <QtCore/QtCore>
#include <QtSql/QSqlDatabase>
#include <QtSql/QSqlQuery>
#ifdef Q_OS_WIN
#include <windows.h>
#include <wincrypt.h>
#endif

// Profile-local SQLite. The endpoint is authenticated by DPAPI as entropy.
// Never fall back to writing a plaintext key.
class KeyStore {
    QSqlDatabase db;
    static QByteArray protect(QByteArray input, const QString &endpoint, int slot, bool encrypt, bool legacy=false) {
#ifdef Q_OS_WIN
        QByteArray purpose=legacy?("Fukidashi/API/v1/"+endpoint).toUtf8():
            ("Fukidashi/API/v2/"+endpoint+"/"+QString::number(slot)).toUtf8();
        DATA_BLOB in{DWORD(input.size()), reinterpret_cast<BYTE*>(input.data())};
        DATA_BLOB entropy{DWORD(purpose.size()), reinterpret_cast<BYTE*>(purpose.data())};
        DATA_BLOB out{};
        BOOL ok = encrypt
            ? CryptProtectData(&in,L"Fukidashi",&entropy,nullptr,nullptr,CRYPTPROTECT_UI_FORBIDDEN,&out)
            : CryptUnprotectData(&in,nullptr,&entropy,nullptr,nullptr,CRYPTPROTECT_UI_FORBIDDEN,&out);
        if (!ok) return {};
        QByteArray result(reinterpret_cast<char*>(out.pbData),int(out.cbData));
        SecureZeroMemory(out.pbData,out.cbData);
        LocalFree(out.pbData);
        return result;
#else
        Q_UNUSED(input); Q_UNUSED(endpoint); Q_UNUSED(slot); Q_UNUSED(encrypt); Q_UNUSED(legacy);
        return {};
#endif
    }
public:
    bool open(const QString &folder){
#ifdef Q_OS_WIN
        if(!QDir().mkpath(folder))return false;
        db=QSqlDatabase::addDatabase("QSQLITE",QUuid::createUuid().toString());
        db.setDatabaseName(folder+"/credentials.sqlite");
        if(!db.open())return false;
        QSqlQuery q(db);
        if(!q.exec("PRAGMA secure_delete=ON")||
           !q.exec("CREATE TABLE IF NOT EXISTS credentials(endpoint TEXT NOT NULL, slot INTEGER NOT NULL DEFAULT 0, secret BLOB NOT NULL, PRIMARY KEY(endpoint,slot))"))return false;
        // Move credentials written by earlier single-key builds into slot zero.
        if(!q.exec("PRAGMA table_info(credentials)"))return false;
        while(q.next())if(q.value(1).toString()=="slot")return true;
        q.finish();
        if(!db.transaction())return false;
        if(q.exec("ALTER TABLE credentials RENAME TO credentials_v1") &&
           q.exec("CREATE TABLE credentials(endpoint TEXT NOT NULL, slot INTEGER NOT NULL DEFAULT 0, secret BLOB NOT NULL, PRIMARY KEY(endpoint,slot))") &&
           q.exec("INSERT INTO credentials(endpoint,slot,secret) SELECT endpoint,0,secret FROM credentials_v1") &&
           q.exec("DROP TABLE credentials_v1") && db.commit())return true;
        db.rollback();
        return false;
#else
        Q_UNUSED(folder);
        return false;
#endif
    }
    bool read(const QString &endpoint,QString &key){
        return read(endpoint,0,key);
    }
    bool read(const QString &endpoint,int slot,QString &key){
        key.clear();
        if(!db.isOpen())return false;
        QSqlQuery q(db);
        q.prepare("SELECT secret FROM credentials WHERE endpoint=? AND slot=?");
        q.addBindValue(endpoint);q.addBindValue(slot);
        if(!q.exec())return false;
        if(!q.next())return true;
        auto encrypted=q.value(0).toByteArray();
        auto plain=protect(encrypted,endpoint,slot,false);
        if(plain.isEmpty()&&slot==0)plain=protect(encrypted,endpoint,slot,false,true);
        key=QString::fromUtf8(plain);
        return !key.isEmpty();
    }
    bool save(const QString &endpoint,const QString &key){
        return save(endpoint,0,key);
    }
    bool save(const QString &endpoint,int slot,const QString &key){
        if(!db.isOpen())return false;
        auto blob=protect(key.toUtf8(),endpoint,slot,true);
        if(blob.isEmpty()||key.isEmpty())return false;
        QSqlQuery q(db);
        q.prepare("INSERT OR REPLACE INTO credentials(endpoint,slot,secret) VALUES(?,?,?)");
        q.addBindValue(endpoint);q.addBindValue(slot);q.addBindValue(blob);
        return q.exec();
    }
    bool forget(const QString &endpoint){
        return forget(endpoint,0);
    }
    bool forget(const QString &endpoint,int slot){
        if(!db.isOpen())return false;
        QSqlQuery q(db);
        q.prepare("DELETE FROM credentials WHERE endpoint=? AND slot=?");
        q.addBindValue(endpoint);q.addBindValue(slot);
        return q.exec();
    }
};
