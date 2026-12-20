#include "project_search.h"

int main(int argc, char **argv) {
    QCoreApplication app(argc, argv);
    QTemporaryDir tmp;
    if (!tmp.isValid()) return 1;
    QDir root(tmp.path());
    if (!root.mkpath("nested/Chương 1") || !root.mkpath(".hidden")) return 2;
    for (auto name : {"book.fuki", "nested/Chương 1/book.FUKI", ".hidden/test.fuki",
                      "ignore.fuki.bak", "project.json"}) {
        QFile file(root.filePath(QString::fromUtf8(name)));
        if (!file.open(QIODevice::WriteOnly)) return 3;
    }
#ifndef Q_OS_WIN
    if (!QFile::link(tmp.path(), root.filePath("nested/cycle"))) return 4;
#endif
    QTemporaryDir profile;
    if (!profile.isValid()) return 5;
    const auto db = profile.filePath("folders.sqlite");
    const auto checkpoint = profile.filePath("scan.partial");
    auto scan = [&](bool stop, bool resume) {
        ProjectSearch::Cache cache;
        if (!cache.open(db)) qFatal("Cannot open index");
        ProjectSearch::Index index;
        if (resume) {
            if (!index.load(checkpoint)) qFatal("Missing checkpoint");
        } else index.pending << tmp.path();
        ProjectSearch::walk(index,cache.records,[=]{return stop;},
            [&](const auto &state,bool save,const auto &updates){
                if (save && (!cache.write(updates) || !state.save(checkpoint))) qFatal("Cannot checkpoint");
            },3);
        return index;
    };
    const auto first = scan(false,false);
    if (first.files.size()!=3 || first.folders!=4 || first.reused) return 6;
    const auto cached=scan(false,false);
    if (cached.files.size()!=3 || cached.reused!=4) return 7;
    QThread::msleep(20);
    if (!QFile::remove(root.filePath(".hidden/test.fuki"))) return 8;
    if (!QFile(root.filePath(".hidden/other.fuki")).open(QIODevice::WriteOnly)) return 9;
    const auto paused=scan(true,false);
    if (paused.pending.isEmpty() || paused.finished) return 10;
    const auto changed=scan(false,true);
    if (changed.reused!=3 || changed.files.size()!=3 ||
        !changed.files.contains(QDir::toNativeSeparators(root.filePath(".hidden/other.fuki")))) return 11;
    return 0;
}
