#pragma once
#include <QtCore/QtCore>
#include <QtSql/QSqlDatabase>
#include <QtSql/QSqlQuery>
#ifdef Q_OS_WIN
#include <windows.h>
#endif

namespace ProjectSearch {
struct Entry {
    qint64 stamp = 0;
    QStringList children, files;
};
using Records = QHash<QString, Entry>;

// Only the coordinator owns a database connection. Workers read a snapshot.
struct Cache {
    QSqlDatabase db;
    Records records;
    ~Cache() {
        if (!db.isValid()) return;
        auto name = db.connectionName();
        db.close();
        db = QSqlDatabase();
        QSqlDatabase::removeDatabase(name);
    }
    bool open(const QString &path) {
        db = QSqlDatabase::addDatabase("QSQLITE", QUuid::createUuid().toString());
        db.setDatabaseName(path);
        if (!db.open()) return false;
        QSqlQuery q(db);
        if (!q.exec("CREATE TABLE IF NOT EXISTS dirs(path TEXT PRIMARY KEY, stamp INTEGER, contents BLOB)")
            || !q.exec("SELECT path,stamp,contents FROM dirs")) return false;
        while (q.next()) {
            Entry e;
            e.stamp = q.value(1).toLongLong();
            QDataStream in(q.value(2).toByteArray());
            in >> e.children >> e.files;
            if (in.status()==QDataStream::Ok) records.insert(q.value(0).toString(),e);
        }
        return true;
    }
    bool write(const Records &updates) {
        if (updates.isEmpty()) return true;
        if (!db.transaction()) return false;
        QSqlQuery q(db);
        if (!q.prepare("INSERT OR REPLACE INTO dirs VALUES(?,?,?)")) {db.rollback();return false;}
        for (auto it=updates.cbegin();it!=updates.cend();++it) {
            QByteArray bytes;
            QDataStream out(&bytes,QIODevice::WriteOnly);
            out << it->children << it->files;
            q.bindValue(0,it.key());
            q.bindValue(1,it->stamp);
            q.bindValue(2,bytes);
            if (!q.exec()) {db.rollback();return false;}
        }
        return db.commit();
    }
};

inline qint64 stamp(const QString &dir) {
#ifdef Q_OS_WIN
    const auto path = QStringLiteral("\\\\?\\") + QDir::toNativeSeparators(dir);
    WIN32_FILE_ATTRIBUTE_DATA data{};
    if (!GetFileAttributesExW(reinterpret_cast<LPCWSTR>(path.utf16()),GetFileExInfoStandard,&data)
        || (data.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_OFFLINE))) return 0;
    return (qint64(data.ftLastWriteTime.dwHighDateTime)<<32) | data.ftLastWriteTime.dwLowDateTime;
#else
    QFileInfo info(dir);
    if (info.isSymLink() || !info.isDir() || !info.isReadable()) return 0;
    return info.lastModified().toMSecsSinceEpoch();
#endif
}
inline QStringList drives() {
    QStringList roots;
#ifdef Q_OS_WIN
    const DWORD mask = GetLogicalDrives();
    for (int i = 0; i < 26; ++i) {
        if (!(mask & (1u << i))) continue;
        const QString root = QString(QChar('A' + i)) + ":\\";
        const auto type = GetDriveTypeW(reinterpret_cast<LPCWSTR>(root.utf16()));
        if (type == DRIVE_FIXED || type == DRIVE_REMOVABLE)
            roots << QDir::fromNativeSeparators(root);
    }
#else
    roots << "/";
    for (const auto &v : QStorageInfo::mountedVolumes()) {
        if (v.device().startsWith("/dev/") && !v.device().startsWith("/dev/loop")
            && v.isReady() && !roots.contains(v.rootPath())) roots << v.rootPath();
    }
#endif
    return roots;
}

// A checkpoint includes work in flight. A directory only becomes complete
// when its children and matches have been added in the same critical section.
struct Index {
    QStringList pending, files, seeded;
    int folders = 0, reused = 0;
    qint64 finished = 0;

    bool load(const QString &path) {
        QFile file(path);
        if (!file.open(QIODevice::ReadOnly)) return false;
        const auto json = QJsonDocument::fromJson(file.readAll()).object();
        if (json["version"] != 1 || !json["pending"].isArray() || !json["files"].isArray()) return false;
        for (const auto &s : json["pending"].toArray()) pending << s.toString();
        for (const auto &s : json["seeded"].toArray()) seeded << s.toString();
        for (const auto &s : json["files"].toArray()) files << s.toString();
        folders = json["folders"].toInt();
        reused = json["reused"].toInt();
        finished = json["finished"].toInteger();
        return finished || !pending.isEmpty();
    }
    bool save(const QString &path) const {
        QSaveFile file(path);
        if (!file.open(QIODevice::WriteOnly)) return false;
        const auto data = QJsonDocument(QJsonObject{
            {"version",1}, {"pending",QJsonArray::fromStringList(pending)},
            {"seeded",QJsonArray::fromStringList(seeded)},
            {"files",QJsonArray::fromStringList(files)}, {"folders",folders},
            {"reused",reused},{"finished",finished}}).toJson(QJsonDocument::Compact);
        return file.write(data) == data.size() && file.commit();
    }
};

template<class Stop, class Publish>
void walk(Index &index, const Records &known, Stop stopped, Publish publish, int threads) {
#ifndef Q_OS_WIN
    QSet<QString> mounts{"/proc", "/sys", "/dev", "/run"};
    for (const auto &v : QStorageInfo::mountedVolumes()) mounts.insert(v.rootPath());
    const auto boundaries = mounts;
#endif
    QMutex lock;
    if (index.seeded.isEmpty()) index.seeded=index.pending;
    const QSet<QString> seeded(index.seeded.begin(),index.seeded.end());
    QWaitCondition ready;
    QStringList active;
    Records changes;
    QSet<QString> seen(index.files.begin(), index.files.end());
    QThreadPool pool;
    pool.setMaxThreadCount(threads);
    pool.setThreadPriority(QThread::LowPriority);
    auto work = [&] {
        for (;;) {
            QString dir;
            {
                QMutexLocker guard(&lock);
                while (index.pending.isEmpty() && !active.isEmpty() && !stopped())
                    ready.wait(&lock, 100);
                if (stopped() || index.pending.isEmpty()) return;
                dir = index.pending.takeLast();
                active << dir;
            }
            const auto modified = stamp(dir);
            const auto cached = known.constFind(dir);
            const bool reuse = modified && cached!=known.cend() && cached->stamp==modified;
            Entry entry;
            entry.stamp=modified;
            if (reuse) entry=*cached;
            else if (modified) {
            auto visit = [&](const QString &name, bool directory) {
                if (directory) {
                    if (name == "." || name == "..") return;
                    const auto path = QDir(dir).filePath(name);
#ifndef Q_OS_WIN
                    if (boundaries.contains(path)) return;
#endif
                    entry.children << name;
                } else if (name.endsWith(".fuki", Qt::CaseInsensitive)) {
                    entry.files << name;
                }
            };
#ifdef Q_OS_WIN
            const auto pattern = QStringLiteral("\\\\?\\") + QDir::toNativeSeparators(QDir(dir).filePath("*"));
            WIN32_FIND_DATAW item{};
            HANDLE h = FindFirstFileExW(reinterpret_cast<LPCWSTR>(pattern.utf16()), FindExInfoBasic,
                                        &item, FindExSearchNameMatch, nullptr, FIND_FIRST_EX_LARGE_FETCH);
            if (h != INVALID_HANDLE_VALUE) {
                do {
                    if (item.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_OFFLINE)) continue;
                    visit(QString::fromWCharArray(item.cFileName), item.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY);
                } while (!stopped() && FindNextFileW(h, &item));
                FindClose(h);
            }
#else
            QDirIterator it(dir, QDir::AllEntries | QDir::Hidden | QDir::NoSymLinks | QDir::NoDotAndDotDot);
            while (!stopped() && it.hasNext()) {
                const auto entry = it.nextFileInfo();
                visit(entry.fileName(), entry.isDir());
            }
#endif
            }
            QStringList children;
            for (const auto &name : std::as_const(entry.children)) {
                const auto child = QDir(dir).filePath(name);
                if (seeded.contains(child)) continue;
#ifndef Q_OS_WIN
                if (boundaries.contains(child)) continue;
#endif
                children << child;
            }
            QMutexLocker guard(&lock);
            active.removeOne(dir);
            if (stopped()) {
                index.pending << dir;
                ready.wakeAll();
                return;
            }
            ++index.folders;
            if (reuse) ++index.reused;
            else if (modified) changes.insert(dir, entry);
            index.pending.append(children);
            for (const auto &name : std::as_const(entry.files)) {
                const auto path = QDir::toNativeSeparators(QDir(dir).filePath(name));
                if (!seen.contains(path)) {
                    seen.insert(path);
                    index.files << path;
                }
            }
            if (!children.isEmpty() || active.isEmpty()) ready.wakeAll();
        }
    };
    for (int i=0; i<threads; ++i) pool.start(work);
    QElapsedTimer timer;
    timer.start();
    bool first = true;
    while (!pool.waitForDone(150)) {
        const bool checkpoint = first || timer.elapsed() >= 1000;
        Index snapshot;
        Records delta;
        {
            QMutexLocker guard(&lock);
            snapshot.folders = index.folders;
            snapshot.reused = index.reused;
            snapshot.files = index.files;
            if (checkpoint) {
                snapshot.pending = index.pending;
                snapshot.seeded = index.seeded;
                snapshot.pending.append(active);
                delta.swap(changes);
            }
        }
        publish(snapshot, checkpoint, delta);
        if (checkpoint) timer.restart();
        first = false;
    }
    if (index.pending.isEmpty()) index.finished = QDateTime::currentSecsSinceEpoch();
    publish(index, true, changes);
}
}

