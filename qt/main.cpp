#include <QtWidgets/QApplication>
#include <QtWidgets/QFileDialog>
#include <QtWidgets/QMessageBox>
#include <QtWidgets/QPushButton>
#include <QtWidgets/QInputDialog>
#include <QtWidgets/QLineEdit>
#include <QtGui/QDesktopServices>
#include <QtGui/QIcon>
#include <QtQml/QQmlApplicationEngine>
#include <QtQml/QQmlContext>
#include <QtNetwork/QNetworkAccessManager>
#include <QtNetwork/QNetworkReply>
#include <QtCore/QtCore>
#include "ocr_store.h"
#include "key_store.h"
#include "project_link.h"
#include "project_search.h"

static QString profilePath(){
    const auto base=QCoreApplication::applicationDirPath();
    const auto local=QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation);
    if(!QFileInfo::exists(base+"/portable.flag"))return local;
    const auto id=QCryptographicHash::hash(local.toUtf8(),QCryptographicHash::Sha256).toHex().left(24);
    return base+"/data/profiles/"+QString::fromLatin1(id);
}

static QString norm(QString path) {
    path = QDir::fromNativeSeparators(path);
    if (path.startsWith("//?/UNC/")) return "//" + path.mid(8);
    return path.startsWith("//?/") ? path.mid(4) : path;
}
class ProjectScan final : public QThread {
    Q_OBJECT
public:
    QStringList roots, recent;
    QString cacheDir, jobs;
    std::atomic_bool cancel{false};
    QHash<QString,QString> resolved;
    QStringList uniqueProjects(const QStringList &paths) {
        QStringList output;
        QHash<QString,qsizetype> rows;
        for (const auto &path : paths) {
            QFileInfo f(path);
            auto job = resolved.value(path);
            if (job.isEmpty()) {
                if (!f.isFile() || f.isSymLink()) continue;
                job = ProjectLink::resolve(path);
                if (job.isEmpty()) job = f.absoluteFilePath();
#ifdef Q_OS_WIN
                job = job.toCaseFolded();
#endif
                resolved.insert(path,job);
            }
            if (!rows.contains(job)) {
                rows.insert(job, output.size());
                output << path;
            } else if (f.absolutePath().compare(job,Qt::CaseInsensitive)!=0) {
                output[rows.value(job)] = path;
            }
        }
        return output;
    }
    void run() override {
        using namespace ProjectSearch;
        resolved.clear();
        QDir().mkpath(cacheDir);
        QLockFile lock(cacheDir+"/writer.lock");
        if (!lock.tryLock()) { emit warning("Project index unavailable or in use by another window.");return; }
        const auto scope = QString::fromLatin1(QCryptographicHash::hash(roots.join('\n').toUtf8(),QCryptographicHash::Sha256).toHex());
        const auto file = cacheDir+"/"+scope;
        Index previous, current;
        previous.load(file+".json");
        const int threads=qBound(2,QThread::idealThreadCount()/2,4);
        const bool resume = current.load(file+".partial") && !current.finished;
        if (!previous.files.isEmpty())
            emit batch(previous.files,current.folders,current.reused,threads,resume);
        if (!resume) {
            current = Index{};
            current.pending = roots;
            if (!jobs.isEmpty()) current.pending << jobs;
            // Place recent directories at the top of the work stack. The
            // normal traversal skips these roots to avoid doing them twice.
            for (auto it=recent.crbegin(); it!=recent.crend(); ++it) {
                const auto parent=QFileInfo(*it).absolutePath();
                if (!current.pending.contains(parent)) current.pending << parent;
            }
        }
        QStringList visible = recent + current.files + previous.files;
        visible.removeDuplicates();
        emit batch(uniqueProjects(visible),current.folders,current.reused,threads,resume);
        Cache cache;
        bool writable = cache.open(cacheDir+"/folders.sqlite");
        if (!writable) emit warning("Folder index unavailable. Scanning without it.");
        qsizetype sent = current.files.size();
        bool warned=false;
        walk(current,cache.records,[this]{return cancel.load();},
             [&](const Index &state,bool checkpoint,const Records &delta) {
                if (checkpoint) {
                    if (writable && !cache.write(delta)) {
                        writable=false;
                        emit warning("Could not save the folder index.");
                    }
                    Index saved=state;
                    if (state.finished) saved.files=uniqueProjects(recent+state.files);
                    if (saved.save(file+(state.finished?".json":".partial"))) {
                        if (state.finished) QFile::remove(file+".partial");
                    } else if (!warned) {
                        warned=true;
                        emit warning("Could not save search progress.");
                    }
                }
                if (state.finished || state.files.size()!=sent) {
                    visible = recent + state.files;
                    if (!state.finished) visible += previous.files;
                    visible.removeDuplicates();
                    sent=state.files.size();
                    emit batch(uniqueProjects(visible),state.folders,state.reused,threads,resume);
                } else emit progress(state.folders,state.reused);
             },threads);
    }
signals:
    void batch(QStringList paths, int count, int reused, int threads, bool resumed);
    void progress(int count,int reused);
    void warning(QString message);
};

class Backend : public QObject {
    Q_OBJECT
#define PROP(Type,Name) Q_PROPERTY(Type Name MEMBER Name NOTIFY changed) public: Type Name{};
    PROP(QString,packId)
    Q_PROPERTY(double packProgress MEMBER packProgress NOTIFY packProgressChanged)
    double packProgress=0;
    PROP(QString,folder)
    PROP(int,imageCount)
    PROP(QString,job)
    PROP(QString,status)
    PROP(QString,endpoint)
    PROP(QString,apiName)
    PROP(QString,model)
    PROP(QString,target)
    PROP(QString,version)
    PROP(QString,updateStatus)
    PROP(QString,latestVersion)
    PROP(QString,updateAssetName)
    PROP(bool,updateAvailable)
    PROP(bool,updateBusy)
    Q_PROPERTY(double updateProgress MEMBER updateProgress NOTIFY updateProgressChanged)
    double updateProgress=0;
    PROP(bool,busy)
    PROP(bool,keyConfigured)
    PROP(bool,keySaved)
    PROP(int,keySlot)
    PROP(bool,secureStorage)
    PROP(int,cpuLimit)
    PROP(int,cpuThreads)
    PROP(bool,keepWarm)
    PROP(bool,hasProject)
    PROP(QString,resumeLabel)
    PROP(QString,resumeDir)
    PROP(QString,projectLink)
    PROP(double,progress)
    PROP(QStringList,models)
    PROP(QStringList,lineup)
    Q_PROPERTY(QVariantList onnxModels MEMBER onnxModels NOTIFY inventoryChanged)
    QVariantList onnxModels;
    Q_PROPERTY(QVariantList apiServices MEMBER apiServices NOTIFY changed)
    QVariantList apiServices;
    Q_PROPERTY(QVariantMap project MEMBER project NOTIFY projectChanged)
    QVariantMap project;
private:
    ProjectScan projectScan;
    QString base=QCoreApplication::applicationDirPath(),storage=base+"/data",modelRoot,key;
    QHash<QString,QString> sessionKeys;
    static QString sessionId(const QString &url,int slot){return url+"\n"+QString::number(slot);}
    QSettings prefs{profilePath()+"/desktop.ini",QSettings::IniFormat};
    KeyStore vault;
    QNetworkAccessManager network;
    QProcess worker;
    QByteArray buffer;
    QJsonObject result;
    QString operation;
    bool cancelled=false;
    bool importing=false;
    QString selectedSource,importSource;
    QString updateAssetUrl,updateShaUrl,updateExpectedSha,updateTempDir,updateFilePath;
    qint64 updateAssetSize=0;
    QPointer<QNetworkReply> updateReply;
    QFile updateFile;
    QCryptographicHash updateHash{QCryptographicHash::Sha256};
    bool updateDataFailure=false;
    static QVersionNumber parseSemver(QString tag){
        tag=tag.trimmed();
        if(tag.startsWith('v',Qt::CaseInsensitive))tag=tag.mid(1);
        const int sep=tag.indexOf(QRegularExpression("[-+]"));
        if(sep>=0)tag=tag.left(sep);
        return QVersionNumber::fromString(tag).normalized();
    }
    static bool isTrustedUpdateUrl(const QUrl &url){
        const auto host=url.host().toLower();
        return url.scheme()=="https" && (host=="github.com" || host.endsWith(".github.com") || host.endsWith(".githubusercontent.com"));
    }
    void cleanupUpdateTemp(){
        updateFile.close();
        if(!updateTempDir.isEmpty()){QDir(updateTempDir).removeRecursively();updateTempDir.clear();}
        updateFilePath.clear();
    }
    void startUpdateDownload(){
        const QUrl url(updateAssetUrl);
        if(!isTrustedUpdateUrl(url)){
            updateBusy=false;updateStatus="Refusing untrusted download URL";cleanupUpdateTemp();emit changed();return;
        }
        updateTempDir=QDir::tempPath()+"/fukidashi-update-"+QUuid::createUuid().toString(QUuid::Id128);
        if(!QDir().mkpath(updateTempDir)){
            updateBusy=false;updateStatus="Cannot create temporary update folder";emit changed();return;
        }
        updateFilePath=updateTempDir+"/"+QFileInfo(updateAssetName).fileName();
        updateFile.setFileName(updateFilePath);
        if(!updateFile.open(QIODevice::WriteOnly)){
            updateBusy=false;updateStatus="Cannot write update: "+updateFile.errorString();cleanupUpdateTemp();emit changed();return;
        }
        updateHash.reset();updateDataFailure=false;updateProgress=0;emit updateProgressChanged();
        updateStatus="Downloading "+updateAssetName+"…";emit changed();
        QNetworkRequest req{url};
        req.setTransferTimeout(120000);
        req.setAttribute(QNetworkRequest::RedirectPolicyAttribute,QNetworkRequest::NoLessSafeRedirectPolicy);
        req.setRawHeader("User-Agent",("Fukidashi-Desktop/"+version).toUtf8());
        updateReply=network.get(req);
        updateReply->setReadBufferSize(1024*1024);
        connect(updateReply,&QIODevice::readyRead,this,[this]{
            if(!updateReply)return;
            const auto bytes=updateReply->readAll();
            if(updateFile.write(bytes)!=bytes.size()){updateDataFailure=true;updateReply->abort();return;}
            updateHash.addData(bytes);
            if(updateAssetSize>0){
                updateProgress=qBound(0.0,double(updateFile.size())/double(updateAssetSize),1.0);
                emit updateProgressChanged();
            }
        });
        connect(updateReply,&QNetworkReply::finished,this,[this]{
            auto r=updateReply.data();updateReply=nullptr;r->deleteLater();
            if(r->error()!=QNetworkReply::NoError){
                const bool cancelledErr=r->error()==QNetworkReply::OperationCanceledError;
                updateBusy=false;
                updateStatus=updateDataFailure?"Could not write update file":cancelledErr?"Update cancelled":"Download failed: "+r->errorString();
                cleanupUpdateTemp();emit changed();return;
            }
            const auto tail=r->readAll();
            if(!tail.isEmpty()){
                if(updateFile.write(tail)!=tail.size()){
                    updateBusy=false;updateStatus="Could not write update file";cleanupUpdateTemp();emit changed();return;
                }
                updateHash.addData(tail);
            }
            updateFile.flush();
            const qint64 written=updateFile.size();
            updateFile.close();
            if(updateAssetSize>0 && written!=updateAssetSize){
                updateBusy=false;updateStatus="Incomplete download";cleanupUpdateTemp();emit changed();return;
            }
            if(!updateExpectedSha.isEmpty() && QString::fromLatin1(updateHash.result().toHex())!=updateExpectedSha){
                updateBusy=false;updateStatus="SHA-256 verification failed";cleanupUpdateTemp();emit changed();return;
            }
            launchDownloadedUpdate();
        });
    }
    void launchDownloadedUpdate(){
#ifdef Q_OS_WIN
        const QString scriptPath=updateTempDir+"/apply_update.cmd";
        const QString currentExe=QDir::toNativeSeparators(QCoreApplication::applicationFilePath());
        const QString appDir=QDir::toNativeSeparators(QCoreApplication::applicationDirPath());
        const QString pkg=QDir::toNativeSeparators(updateFilePath);
        const qint64 pid=QCoreApplication::applicationPid();
        const bool isZip=updateFilePath.endsWith(".zip",Qt::CaseInsensitive);
        QFile script(scriptPath);
        if(!script.open(QIODevice::WriteOnly|QIODevice::Text)){
            updateBusy=false;updateStatus="Downloaded to "+pkg+" (failed to create updater script)";emit changed();return;
        }
        QTextStream out(&script);
        out << "@echo off\r\n"
            << "setlocal\r\n"
            << "set /a tries=0\r\n"
            << ":wait\r\n"
            << "tasklist /FI \"PID eq " << pid << "\" 2>nul | find \"" << pid << "\" >nul\r\n"
            << "if errorlevel 1 goto apply\r\n"
            << "set /a tries+=1\r\n"
            << "if %tries% geq 60 goto apply\r\n"
            << "timeout /t 1 /nobreak >nul\r\n"
            << "goto wait\r\n"
            << ":apply\r\n";
        if(isZip){
            const QString extractDir=QDir::toNativeSeparators(updateTempDir+"/extracted");
            out << "powershell -NoProfile -ExecutionPolicy Bypass -Command \""
                << "Expand-Archive -Path '" << QString(pkg).replace("'","''") << "' -DestinationPath '" << QString(extractDir).replace("'","''") << "' -Force; "
                << "$src = '" << QString(extractDir).replace("'","''") << "'; "
                << "$dirs = @(Get-ChildItem -LiteralPath $src -Directory); "
                << "$files = @(Get-ChildItem -LiteralPath $src -File); "
                << "if ($dirs.Count -eq 1 -and $files.Count -eq 0) { $src = $dirs[0].FullName }; "
                << "Copy-Item (Join-Path $src '*') '" << QString(appDir).replace("'","''") << "' -Recurse -Force"
                << "\"\r\n";
        } else {
            out << "\"" << pkg << "\" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS\r\n";
        }
        out << "start \"\" \"" << currentExe << "\"\r\n"
            << "endlocal\r\n";
        script.close();
        if(!QProcess::startDetached("cmd.exe",{"/c","start","", "/min", QDir::toNativeSeparators(scriptPath)})){
            updateBusy=false;updateStatus="Downloaded to "+pkg+" — run it to finish updating.";emit changed();return;
        }
        updateStatus="Installing update and restarting…";emit changed();
        QTimer::singleShot(150,qApp,&QCoreApplication::quit);
#else
        updateBusy=false;
        updateStatus="Downloaded to "+updateFilePath;
        QDesktopServices::openUrl(QUrl::fromLocalFile(updateTempDir));
        emit changed();
#endif
    }
    void remember(const QString &dir){
        prefs.setValue("pendingJob",dir);
        prefs.setValue("pendingSource",selectedSource);
        prefs.sync();
        checkJob(dir);
    }
    bool checkJob(QString dir){
        resumeLabel.clear();resumeDir.clear();
        if(dir.isEmpty())return false;
        QFile file(dir+"/project.json");
        if(!file.open(QIODevice::ReadOnly))return false;
        const auto pages=QJsonDocument::fromJson(file.readAll()).object()["pages"].toArray();
        int complete=0,translated=0;
        for(auto v:pages){
            auto state=v.toObject()["desktop_auto"].toObject()["status"].toString();
            if(state=="complete")++complete;
            if(state=="translated")++translated;
        }
        if(complete==pages.size())return false;
        resumeDir=dir;
        resumeLabel=QString("%1/%2 saved").arg(complete+translated).arg(pages.size());
        return true;
    }
    void continueJob(){
        if(!apiEnabled()){info("Enable a service in API & Models first");return;}
        if(!checkJob(resumeDir)){info("No pending pages in this project");return;}
        if(!valid(endpoint)||model.isEmpty()||(key.isEmpty()&&QUrl(endpoint).host()=="tokenharbor.ai")){
            info("Configure the API endpoint, key and model first");return;
        }
        run({{"op","prepare"},{"automatic",true},{"folder",resumeDir},{"endpoint",endpoint},{"key",key},{"model",model},{"target",target}});
    }
    void info(const QString &s){status=s;emit changed();emit networkMessage(s);}
    void readLines(){
        buffer+=worker.readAllStandardOutput();
        while(buffer.contains('\n')){
            int end=buffer.indexOf('\n');
            auto event=QJsonDocument::fromJson(buffer.left(end)).object();
            buffer.remove(0,end+1);
            if(event.contains("ok"))result=event;
            if(!event.contains("status"))continue;
            status=event["status"].toString();
            static QRegularExpression page("Page (\\d+)/(\\d+)");
            auto m=page.match(status);
            if(m.hasMatch()&&m.captured(2).toInt()>0)
                progress=(m.captured(1).toInt()-0.5)/m.captured(2).toInt();
            emit changed();
        }
    }
    void run(QJsonObject input){
        if(busy)return;
        auto env=worker.processEnvironment();
        const QString routes[]={"en","latin","han","korean"};
        const QString envKeys[]={"FUKIDASHI_OCR_CUSTOM_EN","FUKIDASHI_OCR_CUSTOM_LATIN","FUKIDASHI_OCR_CUSTOM_HAN","FUKIDASHI_OCR_CUSTOM_KO"};
        for(int i=0;i<4;i++){
            const auto prefix=envKeys[i];
            const auto modelPath=prefs.value("customOcr/"+routes[i]+"/model").toString();
            const auto dictPath=prefs.value("customOcr/"+routes[i]+"/dictionary").toString();
            env.remove(prefix+"_MODEL");env.remove(prefix+"_DICT");
            if(!modelPath.isEmpty()&&!dictPath.isEmpty()&&QFileInfo(modelPath).isFile()&&QFileInfo(dictPath).isFile()){
                env.insert(prefix+"_MODEL",modelPath);env.insert(prefix+"_DICT",dictPath);
            }
        }
        for(const auto &service:apiServices){
            const auto entry=service.toMap();
            if(entry["endpoint"].toString()!=endpoint)continue;
            const auto options=entry["options"].toMap();
            env.insert("FUKIDASHI_API_TIMEOUT",options.value("timeout",90).toString());
            env.insert("FUKIDASHI_API_RETRIES",options.value("retries",2).toString());
            env.insert("FUKIDASHI_API_MINIMAL",options.value("minimal",false).toBool()?"1":"0");
        }
        env.insert("FUKIDASHI_ORT_THREADS",QString::number(cpuThreads?cpuThreads:cpuLimit));
        env.insert("FUKIDASHI_OCR_SENSITIVITY",QString::number(detectionSensitivity()/100.0));
        env.insert("FUKIDASHI_RETAIN_STAGE_SESSIONS",keepWarm?"1":"0");
        env.insert("FUKIDASHI_SESSION_RECYCLE_PAGES",keepWarm?"0":"1");
        worker.setProcessEnvironment(env);
        result={}; buffer.clear(); cancelled=false; busy=true; progress=0;
        operation=input["op"].toString();status="Starting Rust engine…";emit changed();
        worker.start(base+"/fukidashi-core"
#ifdef Q_OS_WIN
          ".exe"
#endif
        ,{"--bridge"});
        worker.write(QJsonDocument(input).toJson(QJsonDocument::Compact));worker.closeWriteChannel();
    }
    void load(const QString &dir,bool open) {
        QFile f(dir+"/project.json");
        if(!f.open(QIODevice::ReadOnly)){info("Cannot read project.json");return;}
        auto object=QJsonDocument::fromJson(f.readAll()).object();
        if(object["pages"].toArray().isEmpty()){info("Project contains no pages");return;}
        job=dir;project=object.toVariantMap();hasProject=true;
        emit changed();emit projectChanged();if(open)emit projectOpened();
    }
    OcrStore packs;
    std::function<void()> activateImport;
    QThreadPool inventoryPool;
    int inventoryGeneration=0;
    QString ownedCustomModelDirectory(const QString &route,const QString &modelPath,const QString &dictPath) const {
        QFileInfo modelInfo(modelPath),dictInfo(dictPath);
        if(modelInfo.fileName()!="model.onnx"||dictInfo.fileName()!="dictionary.txt"||
           modelInfo.isSymLink()||dictInfo.isSymLink()||modelInfo.isJunction()||dictInfo.isJunction()||
           !modelInfo.isFile()||!dictInfo.isFile())return {};
        const auto directory=modelInfo.canonicalPath();
        if(directory.isEmpty()||dictInfo.canonicalPath()!=directory)return {};
        QDir routeDirectory(directory);
        if(!routeDirectory.cdUp()||routeDirectory.dirName()!=route||
           !routeDirectory.cdUp()||routeDirectory.dirName()!="custom_ocr")return {};
        const QSet<QString> expected{"model.onnx","dictionary.txt","model.json"};
        QSet<QString> actual;
        for(const auto &entry:QDir(directory).entryInfoList(QDir::AllEntries|QDir::Hidden|QDir::System|QDir::NoDotAndDotDot)){
            if(entry.isSymLink()||entry.isJunction()||!entry.isFile()||!expected.contains(entry.fileName()))return {};
            actual.insert(entry.fileName());
        }
        if(actual!=expected)return {};
        return directory;
    }
    void scan(){
        const auto generation=++inventoryGeneration;
        const auto folder=modelRoot;
        inventoryPool.clear();
        inventoryPool.start([this,folder,generation]{
            const auto rows=OcrStore::inventory(folder);
            QMetaObject::invokeMethod(this,[this,rows,generation]{
                if(generation==inventoryGeneration) applyInventory(rows);
            },Qt::QueuedConnection);
        });
    }
    void applyInventory(const QVariantList &rows){
        onnxModels=rows;
        const QString routes[]={"en","latin","han","korean"};
        const QString names[]={"English","Latin languages","Chinese / Japanese","Korean"};
        for(int i=0;i<4;i++){
            const auto route=routes[i];
            const auto modelPath=prefs.value("customOcr/"+route+"/model").toString();
            const auto dictPath=prefs.value("customOcr/"+route+"/dictionary").toString();
            if(!QFileInfo(modelPath).isFile()||!QFileInfo(dictPath).isFile())continue;
            const auto label=prefs.value("customOcr/"+route+"/name",names[i]).toString();
            const auto size=QFileInfo(modelPath).size()+QFileInfo(dictPath).size();
            onnxModels<<QVariant(QVariantMap{{"id","custom-"+route},{"custom",true},{"route",route},
                {"category","OCR"},{"name",label},{"description",QString("Custom PP-OCR CTC · %1 · active").arg(route)},
                {"present",true},{"installed",true},{"size",QString::number(size/1048576.,'f',1)+" MiB"}});
        }
        emit inventoryChanged();
        emit changed();
    }
    bool valid(const QString &s){
        QUrl u(s,QUrl::StrictMode);
        return u.isValid()&&!u.host().isEmpty()&&u.userInfo().isEmpty()&&!u.hasQuery()&&!u.hasFragment()
          &&(u.scheme()=="https"||(u.scheme()=="http"&&(u.host()=="localhost"||u.host()=="127.0.0.1"||u.host()=="::1")));
    }
public:
    Q_INVOKABLE bool apiEnabled() const {
        for(const auto &v:apiServices){auto m=v.toMap();if(m["endpoint"].toString()==endpoint)return m["enabled"].toBool()&&!model.trimmed().isEmpty();}
        return !endpoint.trimmed().isEmpty() && !model.trimmed().isEmpty();
    }
    ~Backend() override {
        stopSearch();
        projectScan.wait();
        inventoryPool.waitForDone();
    }
    Q_INVOKABLE QStringList projectDrives() const { return ProjectSearch::drives(); }
    Q_INVOKABLE QStringList excludedDrives() const {
        return prefs.value("qa/excludedDrives").toStringList();
    }
    Q_INVOKABLE void setExcludedDrives(const QStringList &roots) {
        prefs.setValue("qa/excludedDrives", roots);
    }
    Q_INVOKABLE void findProjects() {
        if (projectScan.isRunning()) return;
        projectScan.roots = ProjectSearch::drives();
        const auto excluded = excludedDrives();
        const auto home = QStorageInfo(base).rootPath();
        for (const auto &drive : excluded) projectScan.roots.removeAll(drive);
        projectScan.jobs=projectScan.roots.contains(home)?storage+"/jobs":QString();
        projectScan.recent.clear();
        const auto recent=prefs.value("qa/recent",QStringList{prefs.value("lastFuki").toString()}).toStringList();
        for (const auto &item : recent) {
            const auto path = QDir::fromNativeSeparators(item);
            for (const auto &root : std::as_const(projectScan.roots)) {
                if (path.startsWith(root.endsWith('/')?root:root+"/")) {
                    projectScan.recent << QDir::toNativeSeparators(path);
                    break;
                }
            }
        }
        projectScan.cacheDir=profilePath()+"/project-index";
        projectScan.cancel=false;
        projectScan.start(QThread::LowPriority);
    }
    Q_INVOKABLE void stopSearch() { projectScan.cancel=true; }
    Q_INVOKABLE bool clearProjectCache() {
        if (projectScan.isRunning()) return false;
        QDir dir(profilePath()+"/project-index");
        if (dir.exists()) {
            QLockFile lock(dir.filePath("writer.lock"));
            if (!lock.tryLock()) return false;
            const QStringList patterns{"*.json","*.partial","folders.sqlite","folders.sqlite-journal"};
            for (const auto &name : dir.entryList(patterns,QDir::Files|QDir::NoSymLinks))
                if (!dir.remove(name)) return false;
        }
        prefs.setValue("qa/recent",QStringList{});
        return true;
    }
    void rememberLink(const QString &path) {
        prefs.setValue("lastFuki",path);
        auto list=prefs.value("qa/recent").toStringList();
        list.removeAll(path);
        list.prepend(path);
        prefs.setValue("qa/recent",list.mid(0,16));
        emit linkSaved();
    }
    Backend(){
        inventoryPool.setMaxThreadCount(1);
        inventoryPool.setThreadPriority(QThread::LowPriority);
        connect(&projectScan, &ProjectScan::batch, this, &Backend::searchBatch, Qt::QueuedConnection);
        connect(&projectScan, &ProjectScan::progress, this, &Backend::searchProgress, Qt::QueuedConnection);
        connect(&projectScan, &ProjectScan::warning, this, &Backend::networkMessage, Qt::QueuedConnection);
        connect(&projectScan, &QThread::finished, this, &Backend::searchDone, Qt::QueuedConnection);
        QDir().mkpath(storage);
        cpuLimit=qBound(1,QThread::idealThreadCount(),64);
        cpuThreads=qBound(0,prefs.value("cpuThreads",0).toInt(),cpuLimit);
        keepWarm=prefs.value("keepWarm",true).toBool();
        secureStorage=vault.open(profilePath());
        modelRoot=prefs.value("modelsDir",qEnvironmentVariable("FUKIDASHI_MODELS_DIR",QDir("E:/Fukidashi/models").exists()?"E:/Fukidashi/models":storage+"/models")).toString();
        version="0.3.1";status="Choose an image folder";
        target=prefs.value("target","Vietnamese").toString();
        endpoint=prefs.value("endpoint","https://tokenharbor.ai/v1").toString();
        keySlot=qMax(0,prefs.value("keySlot",0).toInt());
        keySaved=secureStorage&&vault.read(endpoint,keySlot,key)&&!key.isEmpty();
        keyConfigured=keySaved;
        apiName=prefs.value("apiName","TokenHarbor").toString();
        model=prefs.value("model","deepseek-v4.1-flash:free").toString();
        lineup=prefs.value("lineup",QStringList{model}).toStringList();
        auto savedServices=QJsonDocument::fromJson(prefs.value("apiServices").toByteArray()).array();
        for(const auto &v:savedServices) {
            auto item=v.toObject();
            QString u=item["endpoint"].toString(),secret;
            if(u.isEmpty())continue;
            int slotCount=item["slotsCount"].toInt(1);
            bool has=false;
            for(int slot=0;slot<slotCount;++slot){QString test;has|=secureStorage&&vault.read(u,slot,test)&&!test.isEmpty();}
            apiServices<<QVariantMap{{"name",item["name"].toString()},{"endpoint",u},
                {"models",item["models"].toVariant().toStringList()},
                {"selected",item["selected"].toString()},{"enabled",item["enabled"].toBool(true)},
                {"aliases",item["aliases"].toObject().toVariantMap()},
                {"options",item["options"].toObject().toVariantMap()},
                {"slotsCount",item["slotsCount"].toInt(1)},{"keySaved",has}};
        }
        if(apiServices.isEmpty())apiServices<<QVariantMap{{"name",apiName},{"endpoint",endpoint},
            {"models",lineup},{"aliases",QVariantMap{}},{"selected",model},{"enabled",true},{"keySaved",keySaved},{"slotsCount",1}};
        packs.progress=[this](double p){if(p-packProgress>=0.005||p>=1){packProgress=p;emit packProgressChanged();}};
        packs.finished=[this](QString error){
            busy=false;packId.clear();packProgress=0;emit packProgressChanged();scan();
            info(error.isEmpty()?"OCR models updated":error);
        };
        models=lineup;
        QTimer::singleShot(0,this,&Backend::scan);
        selectedSource=prefs.value("pendingSource").toString();
        checkJob(prefs.value("pendingJob").toString());
        auto env=QProcessEnvironment::systemEnvironment();
        env.remove("FUKIDASHI_API_KEY");
        env.insert("FUKIDASHI_STORAGE_ROOT",storage);
        env.insert("FUKIDASHI_JOBS_ROOT",storage+"/jobs");
        env.insert("FUKIDASHI_CACHE_DIR",storage+"/cache");
        env.insert("FUKIDASHI_TEMP_DIR",storage+"/temp");
        env.insert("FUKIDASHI_EXPORTS_DIR",storage+"/exports");
        env.insert("FUKIDASHI_MODELS_DIR",modelRoot);
        env.insert("FUKIDASHI_PROVIDER","cpu");
#ifdef Q_OS_WIN
        env.insert("ORT_DYLIB_PATH",base+"/onnxruntime.dll");
        worker.setCreateProcessArgumentsModifier([](QProcess::CreateProcessArguments *a){a->flags|=0x08000000;});
#elif defined(Q_OS_LINUX)
        if(QFileInfo::exists(base+"/lib/libonnxruntime.so"))
            env.insert("ORT_DYLIB_PATH",base+"/lib/libonnxruntime.so");
        else if(QFileInfo::exists(base+"/libonnxruntime.so"))
            env.insert("ORT_DYLIB_PATH",base+"/libonnxruntime.so");
#endif
        worker.setProcessEnvironment(env);
        connect(&worker,&QProcess::readyReadStandardOutput,this,&Backend::readLines);
        connect(&worker,&QProcess::errorOccurred,this,[this](QProcess::ProcessError e){
            if(e==QProcess::FailedToStart){activateImport={};importing=false;busy=false;info("Cannot start fukidashi-core");}
        });
        connect(&worker,&QProcess::finished,this,[this](int,QProcess::ExitStatus){
            readLines();busy=false;
            if(operation=="check_ctc"){
                auto publish=std::exchange(activateImport,{});
                if(!cancelled && result["ok"].toBool() && publish)publish();
                else info(result["error"].toString("Model validation failed. The previous selection is unchanged."));
                return;
            }
            if(operation=="prepare" && !importSource.isEmpty()){
                const auto src=importSource;
                importSource.clear();
                if(!cancelled && result["ok"].toBool()){
                    projectLink=ProjectLink::create(src,norm(result["job"].toString()),importing);
                    if(projectLink.isEmpty()){importing=false;info("Cannot write a .fuki file. Check folder permissions.");return;}
                    rememberLink(projectLink);
                    prefs.sync();
                    if(importing)selectedSource=src;
                }
            }
            if(importing){
                importing=false;
                if(!cancelled&&result["ok"].toBool()){
                    remember(norm(result["job"].toString()));
                    if(prefs.status()!=QSettings::NoError){info("Cannot save resume location. Check storage permissions.");return;}
                    continueJob();return;
                }
            }
            if(operation=="prepare"&&!resumeDir.isEmpty()){
                auto dir=resumeDir;
                checkJob(dir);
            }
            if(cancelled){info("Stopped");return;}
            if(!result["ok"].toBool()){info(result["error"].toString("Core exited unexpectedly"));return;}
            progress=1;
            if(operation=="region"){
                status="Region translated";
                emit changed();
                emit regionReady(result.toVariantMap());
                return;
            }
            if(operation=="export"){
                QStringList paths;
                for(const auto &entry:result["exports"].toArray())paths<<norm(entry.toString());
                if(paths.isEmpty())paths<<norm(result["export"].toString());
                info("Exported "+paths.join(" · "));return;
            }
            status=operation=="render"?"Page saved":"Ready";
            load(norm(result["job"].toString()),operation=="prepare");
        });
    }
    Q_INVOKABLE void chooseFolder(){
        auto s=QFileDialog::getExistingDirectory(nullptr,"Select chapter",folder);
        if(!s.isEmpty())selectFolder(s);
    }
    void selectFolder(QString s){
        folder=norm(s);imageCount=QDir(folder).entryList({"*.png","*.jpg","*.jpeg","*.webp"},QDir::Files).size();
        status=imageCount?"Ready":"No supported images";progress=0;emit changed();
    }
    Q_INVOKABLE void start(bool automatic){
        if(busy)return;
        if(folder.isEmpty()||!imageCount){info("Choose a chapter first");return;}
        if(automatic&&(!apiEnabled()||!valid(endpoint)||model.isEmpty())){info("Enable a service and check API settings");return;}
        if(automatic&&key.isEmpty()&&QUrl(endpoint).host()=="tokenharbor.ai"){
            info("Add your TokenHarbor API key in API & Models first.");return;
        }
        if(automatic&&!resumeDir.isEmpty()&&selectedSource==folder){continueJob();return;}
        importSource=folder;importing=automatic;
        run({{"op","prepare"},{"automatic",false},{"folder",folder}});
    }
    Q_INVOKABLE void resumePrevious(bool browse){
        if(busy)return;
        auto dir=browse?QFileDialog::getExistingDirectory(nullptr,"Resume a folder containing project.json",storage+"/jobs"):resumeDir;
        if(dir.isEmpty())return;
        if(!checkJob(dir)){info("Choose an unfinished desktop project");return;}
        if(browse)selectedSource.clear();
        remember(dir);continueJob();
    }
    Q_INVOKABLE void cancel(){if(operation=="prepare"&&busy){cancelled=true;worker.kill();}}
    Q_INVOKABLE void pickFuki(){
        if(busy)return;
        const auto path=QFileDialog::getOpenFileName(nullptr,"Open Fukidashi project",
            prefs.value("lastFuki",folder).toString(),"Fukidashi (*.fuki)");
        if(!path.isEmpty())openFuki(path);
    }
    Q_INVOKABLE void openFuki(const QString &path){
        if (busy) return;
        const auto dir=ProjectLink::resolve(path);
        if(dir.isEmpty()){info("Missing or invalid project. Keep the original job folder with project.json.");return;}
        projectLink=path;
        rememberLink(path);
        if(ProjectLink::automatic(path) && checkJob(dir)){
            if(QMessageBox::question(nullptr,"Unfinished project","Resume translation for unfinished pages? Choose No to open the editor without API calls.",QMessageBox::Yes|QMessageBox::No,QMessageBox::No)==QMessageBox::Yes){
                selectedSource.clear();
                remember(dir);
                continueJob();return;
            }
        }
        load(dir,true);
    }
    Q_INVOKABLE void translateRegion(int index,QVariantMap rect,bool translate=true){
        if(busy || !hasProject)return;
        if(translate&&(!apiEnabled()||!valid(endpoint)||model.isEmpty()||(key.isEmpty()&&QUrl(endpoint).host()=="tokenharbor.ai"))){
            info("Configure an enabled service, key and model first. You can still enter text manually.");return;
        }
        run({{"op","region"},{"job",job},{"index",index},{"bbox",QJsonObject::fromVariantMap(rect)},
             {"translate",translate},{"endpoint",endpoint},{"key",key},{"model",model},{"target",target}});
    }
    Q_INVOKABLE void openProject(){
        QString dir=QFileDialog::getExistingDirectory(nullptr,"Open folder containing project.json",storage+"/jobs");
        if(!dir.isEmpty())load(dir,true);
    }
    Q_INVOKABLE QUrl fileUrl(QString path){
        if(path.isEmpty())return {};
        QString file=QFileInfo(QDir(job).absoluteFilePath(norm(path))).canonicalFilePath();
        if(job.isEmpty()||file.isEmpty())return {};
        if(!file.startsWith(QFileInfo(job).canonicalFilePath()+"/",Qt::CaseInsensitive))return {};
        return QUrl::fromLocalFile(file);
    }
    Q_INVOKABLE void refresh(){if(!busy&&hasProject)load(job,false);}
    Q_INVOKABLE void savePage(int index,QVariantList bubbles,QVariantList strokes,QVariantList annotations,QVariantList removedBubbles){
        run({{"op","render"},{"job",job},{"index",index},{"bubbles",QJsonArray::fromVariantList(bubbles)},{"strokes",QJsonArray::fromVariantList(strokes)},{"annotations",QJsonArray::fromVariantList(annotations)},
             {"removed_bubbles",QJsonArray::fromVariantList(removedBubbles)}});
    }
    Q_INVOKABLE void exportProject(){
        if(busy)return;
        QMessageBox formats;
        formats.setWindowTitle("Approve & Export");
        formats.setText("Choose the chapter export format");
        formats.setInformativeText("CBZ opens in comic readers. PDF opens in document readers.");
        formats.setIcon(QMessageBox::NoIcon);
        formats.setStyleSheet("QMessageBox { background:#252528; color:#f1f3f5; }"
          "QLabel { color:#f1f3f5; min-width:300px; }"
          "QPushButton { background:#36363b; color:#f1f3f5; border:1px solid #515158; border-radius:6px; padding:8px 14px; }"
          "QPushButton:hover { background:#287fdd; }");
        auto cbz=formats.addButton("CBZ",QMessageBox::AcceptRole);
        auto pdf=formats.addButton("PDF",QMessageBox::AcceptRole);
        auto both=formats.addButton("CBZ + PDF",QMessageBox::AcceptRole);
        auto zip=formats.addButton("ZIP",QMessageBox::AcceptRole);
        formats.addButton(QMessageBox::Cancel);
        formats.setDefaultButton(both);
        formats.exec();
        auto selected=formats.clickedButton();
        QString format=selected==cbz?"cbz":selected==pdf?"pdf":selected==both?"both":selected==zip?"zip":"";
        if(format.isEmpty())return;
        const QString ext=format=="both"?"cbz":format;
        const QString filter=ext.toUpper()+" (*."+ext+")";
        QString path=QFileDialog::getSaveFileName(nullptr,format=="both"?"Save CBZ and PDF with the same name":"Export chapter",job+"/chapter."+ext,filter,nullptr,QFileDialog::DontConfirmOverwrite);
        if(path.isEmpty())return;
        path=QFileInfo(path).absoluteFilePath();
        if(!path.endsWith("."+ext,Qt::CaseInsensitive))path+="."+ext;
        QString second=path.left(path.size()-ext.size())+"pdf";
        if(QFile::exists(path)||(format=="both"&&QFile::exists(second))){
            info("Choose a new filename. Existing exports are kept.");return;
        }
        run({{"op","export"},{"job",job},{"destination",path},{"format",format}});
    }
    Q_INVOKABLE void setTarget(QString v){target=v;prefs.setValue("target",target);emit changed();}
    Q_INVOKABLE void setModel(QString v){
        if(!lineup.contains(v))return;
        model=v;prefs.setValue("model",model);
        for(auto &entry:apiServices){
            auto m=entry.toMap();
            if(m["endpoint"].toString()==endpoint){m["selected"]=model;entry=m;}
        }
        saveServiceMetadata();emit changed();
    }
    Q_INVOKABLE int detectionSensitivity() const {
        return qBound(0,prefs.value("detectionSensitivity",50).toInt(),100);
    }
    Q_INVOKABLE void setDetectionSensitivity(int value) {
        prefs.setValue("detectionSensitivity",qBound(0,value,100));
    }
    Q_INVOKABLE void setPerformance(int threads,bool warm){
        if(busy)return;
        cpuThreads=qBound(0,threads,cpuLimit);keepWarm=warm;
        prefs.setValue("cpuThreads",cpuThreads);prefs.setValue("keepWarm",warm);emit changed();
    }
    Q_INVOKABLE QString revealKey(QString url,int slot) {
        url=url.trimmed();
        if(!valid(url)||slot<0)return {};
        if(url==endpoint&&slot==keySlot&&!key.isEmpty())return key;
        auto s=sessionKeys.value(sessionId(url,slot));
        if(!s.isEmpty())return s;
        QString saved;
        return secureStorage&&vault.read(url,slot,saved)?saved:QString{};
    }
    Q_INVOKABLE bool deleteKey(QString url,int slot){
        url=url.trimmed();
        if(!valid(url)||slot<0)return false;
        sessionKeys.remove(sessionId(url,slot));
        if(secureStorage&&!vault.forget(url,slot)){info("Could not delete the API key");return false;}
        if(url==endpoint&&slot==keySlot){key.clear();keyConfigured=keySaved=false;}
        for(int i=0;i<apiServices.size();++i){auto m=apiServices[i].toMap();if(m["endpoint"].toString()==url){bool any=false;for(int n=0;n<m.value("slotsCount",1).toInt();++n){QString other;any|=secureStorage&&vault.read(url,n,other)&&!other.isEmpty();}m["keySaved"]=any;apiServices[i]=m;}}
        saveServiceMetadata();info("API key removed");
        return true;
    }
    Q_INVOKABLE void useService(int index,int slot=0){
        if(index<0||index>=apiServices.size())return;
        auto service=apiServices[index].toMap();
        endpoint=service["endpoint"].toString();apiName=service["name"].toString();
        model=service["selected"].toString();lineup=service["models"].toStringList();
        keySlot=qBound(0,slot,service.value("slotsCount",1).toInt()-1);
        key=sessionKeys.value(sessionId(endpoint,keySlot));
        if(key.isEmpty()&&secureStorage&&!vault.read(endpoint,keySlot,key)){key.clear();info("Could not unlock this service key");return;}
        keyConfigured=!key.isEmpty();keySaved=secureStorage&&keyConfigured;
        prefs.setValue("endpoint",endpoint);prefs.setValue("apiName",apiName);
        prefs.setValue("model",model);prefs.setValue("lineup",lineup);prefs.setValue("keySlot",keySlot);emit changed();
    }
    Q_INVOKABLE void setServiceEnabled(int index,bool enabled){
        if(index<0||index>=apiServices.size())return;
        auto m=apiServices[index].toMap();m["enabled"]=enabled;apiServices[index]=m;
        saveServiceMetadata();emit changed();
    }
    Q_INVOKABLE void removeService(int index){
        if(index<0||index>=apiServices.size()||apiServices.size()<2)return;
        auto entry=apiServices[index].toMap();
        const auto doomed=entry["endpoint"].toString();
        for(int i=0;i<entry.value("slotsCount",1).toInt();++i){
            if(secureStorage&&!vault.forget(doomed,i)){info("Could not delete saved key");return;}
            sessionKeys.remove(sessionId(doomed,i));
        }
        apiServices.removeAt(index);saveServiceMetadata();
        if(doomed==endpoint)useService(0,0);else emit changed();
    }
    Q_INVOKABLE void saveServiceMetadata(){
        QJsonArray a;
        for(const auto &v:apiServices){auto m=v.toMap();a.append(QJsonObject{
          {"name",m["name"].toString()},{"endpoint",m["endpoint"].toString()},
          {"selected",m["selected"].toString()},{"models",QJsonArray::fromStringList(m["models"].toStringList())},
          {"aliases",QJsonObject::fromVariantMap(m["aliases"].toMap())},
          {"options",QJsonObject::fromVariantMap(m["options"].toMap())},
          {"slotsCount",m.value("slotsCount",1).toInt()},
          {"enabled",m["enabled"].toBool()}});}
        prefs.setValue("apiServices",QJsonDocument(a).toJson(QJsonDocument::Compact));
        prefs.sync();
    }
    Q_INVOKABLE bool saveApi(QString name,QString url,QString secret,QString selected,QStringList items,QVariantMap aliases,int slot,QVariantMap options){
        url=url.trimmed();selected=selected.trimmed();
        if(!valid(url)||selected.isEmpty()){info("Use HTTPS or localhost and specify a model");return false;}
        secret=secret.trimmed();
        auto slotKey=sessionKeys.value(sessionId(url,slot));
        if(secret.isEmpty()&&url==endpoint&&slot==keySlot)secret=key;
        if(secret.isEmpty()&&!slotKey.isEmpty())secret=slotKey;
        if(secret.isEmpty()&&secureStorage&&!vault.read(url,slot,secret)){info("Cannot unlock this API key. Enter it again.");return false;}
        bool stored=false;
        if(secureStorage&&!secret.isEmpty()){
            stored=vault.save(url,slot,secret);
            if(!stored){info("Could not encrypt or save key. Previous settings retained.");return false;}
        }
        key=secret;keySlot=slot;keyConfigured=!key.isEmpty();keySaved=stored;
        if(!secret.isEmpty())sessionKeys.insert(sessionId(url,slot),secret);
        apiName=name;endpoint=url;model=selected;lineup=items;
        if(!lineup.contains(model))lineup.prepend(model);
        int serviceIndex=-1;
        for(int i=0;i<apiServices.size();++i)if(apiServices[i].toMap()["endpoint"].toString()==url){serviceIndex=i;break;}
        QVariantMap entry{{"name",name},{"endpoint",url},{"models",lineup},{"aliases",aliases},
            {"options",options},
            {"selected",model},{"enabled",serviceIndex<0||apiServices[serviceIndex].toMap()["enabled"].toBool()},{"keySaved",stored||keySaved},
            {"slotsCount",qMax(slot+1,serviceIndex>=0?apiServices[serviceIndex].toMap().value("slotsCount",1).toInt():1)}};
        if(serviceIndex<0)apiServices<<entry;else apiServices[serviceIndex]=entry;
        prefs.setValue("apiName",apiName);prefs.setValue("endpoint",endpoint);
        prefs.setValue("model",model);prefs.setValue("lineup",lineup);prefs.setValue("keySlot",keySlot);prefs.sync();
        saveServiceMetadata();
        if(prefs.status()!=QSettings::NoError){info("Cannot write settings to this profile");return false;}
        info(keySaved?"Settings saved · key encrypted locally":keyConfigured?"Secure storage unavailable · session key only":"Settings saved without a key");
        return true;
    }
    Q_INVOKABLE void fetchModels(QString url,QString secret){
        url=url.trimmed();if(!valid(url)){info("Invalid endpoint");return;}
        if(url.endsWith("/"))url.chop(1);
        QNetworkRequest req{QUrl(url+"/models")};
        req.setAttribute(QNetworkRequest::RedirectPolicyAttribute,QNetworkRequest::ManualRedirectPolicy);
        req.setTransferTimeout(20000);
        if(!secret.isEmpty())req.setRawHeader("Authorization","Bearer "+secret.trimmed().toUtf8());
        auto reply=network.get(req);
        connect(reply,&QNetworkReply::finished,this,[this,reply,url]{
            reply->deleteLater();
            if(reply->error()){info(reply->errorString());emit modelsFetched(url,{});return;}
            QStringList list;
            for(auto v:QJsonDocument::fromJson(reply->readAll()).object()["data"].toArray()){
                auto id=v.toObject()["id"].toString();if(!id.isEmpty())list<<id;
            }
            if(list.isEmpty()){info("No models returned");emit modelsFetched(url,{});return;}
            list.removeDuplicates();list.sort();models=list;info(QString::number(list.size())+" models available");emit modelsFetched(url,list);
        });
    }
    Q_INVOKABLE void checkHealth(QString url,QString secret,QString modelId){
        url=url.trimmed(); modelId=modelId.trimmed();
        if(!valid(url)||modelId.isEmpty()){emit healthResult(modelId,false,"Invalid endpoint or model");return;}
        if(url.endsWith("/"))url.chop(1);
        QNetworkRequest req{QUrl(url+"/chat/completions")};
        req.setHeader(QNetworkRequest::ContentTypeHeader,"application/json");
        req.setAttribute(QNetworkRequest::RedirectPolicyAttribute,QNetworkRequest::ManualRedirectPolicy);
        req.setTransferTimeout(20000);
        if(!secret.isEmpty())req.setRawHeader("Authorization","Bearer "+secret.trimmed().toUtf8());
        QJsonObject body{{"model",modelId},{"stream",false},{"max_tokens",1},
          {"messages",QJsonArray{QJsonObject{{"role","user"},{"content","hi"}}}}};
        auto reply=network.post(req,QJsonDocument(body).toJson(QJsonDocument::Compact));
        connect(reply,&QNetworkReply::finished,this,[this,reply,modelId]{
            auto code=reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
            auto raw=reply->readAll();
            auto doc=QJsonDocument::fromJson(raw);
            const auto choices=doc.object()["choices"].toArray();
            const auto choice=choices.isEmpty()?QJsonObject{}:choices.first().toObject();
            bool ok=!reply->error()&&code>=200&&code<300&&!doc.object().contains("error")
                && (choice["message"].isObject()||!choice["finish_reason"].toString().isEmpty());
            QString message=ok?"Healthy":code>=200&&code<300?"Invalid response":code?"HTTP "+QString::number(code):"Network error";
            emit healthResult(modelId,ok,message);
            info(modelId+" · "+message);
            reply->deleteLater();
        });
    }
    Q_INVOKABLE void openReleases(){QDesktopServices::openUrl(QUrl("https://github.com/Yuukitake/fukidashi-mcp/releases"));}
    Q_INVOKABLE void checkUpdates(){
        if(updateBusy)return;
        updateAvailable=false;latestVersion.clear();updateAssetName.clear();
        updateAssetUrl.clear();updateShaUrl.clear();updateAssetSize=0;
        updateStatus="Checking releases…";emit changed();
        QNetworkRequest req{QUrl("https://api.github.com/repos/Yuukitake/fukidashi-mcp/releases/latest")};
        req.setTransferTimeout(15000);
        req.setAttribute(QNetworkRequest::RedirectPolicyAttribute,QNetworkRequest::NoLessSafeRedirectPolicy);
        req.setRawHeader("User-Agent",("Fukidashi-Desktop/"+version).toUtf8());
        auto r=network.get(req);
        connect(r,&QNetworkReply::finished,this,[this,r]{
            r->deleteLater();
            if(r->error()!=QNetworkReply::NoError){
                updateStatus="Update check failed: "+r->errorString();emit changed();return;
            }
            const auto obj=QJsonDocument::fromJson(r->readAll()).object();
            const QString tag=obj["tag_name"].toString().trimmed();
            if(tag.isEmpty()){
                updateStatus="No release information available";emit changed();return;
            }
            latestVersion=tag;
            const auto assets=obj["assets"].toArray();
            QJsonObject picked;
#ifdef Q_OS_WIN
            for(const auto &v:assets){
                const auto a=v.toObject();
                const auto n=a["name"].toString().toLower();
                if(n.endsWith(".exe") && n.contains("setup")){picked=a;break;}
            }
            if(picked.isEmpty()){
                for(const auto &v:assets){
                    const auto a=v.toObject();
                    const auto n=a["name"].toString().toLower();
                    if(n.startsWith("fukidashi-desktop-") && n.endsWith("-windows-x86_64.zip")){picked=a;break;}
                }
            }
            if(picked.isEmpty()){
                for(const auto &v:assets){
                    const auto a=v.toObject();
                    const auto n=a["name"].toString().toLower();
                    if(n.endsWith("-windows-x86_64.zip")){picked=a;break;}
                }
            }
#elif defined(Q_OS_LINUX)
            for(const auto &v:assets){
                const auto a=v.toObject();
                const auto n=a["name"].toString().toLower();
                if(n.startsWith("fukidashi-desktop-") && n.endsWith("-linux-x86_64.tar.gz")){picked=a;break;}
            }
#endif
            if(!picked.isEmpty()){
                updateAssetName=picked["name"].toString();
                updateAssetUrl=picked["browser_download_url"].toString();
                updateAssetSize=picked["size"].toInteger();
                const QString wantSha=updateAssetName.toLower()+".sha256";
                for(const auto &v:assets){
                    const auto a=v.toObject();
                    if(a["name"].toString().toLower()==wantSha){
                        updateShaUrl=a["browser_download_url"].toString();break;
                    }
                }
            }
            const bool newer=QVersionNumber::compare(parseSemver(tag),parseSemver(version))>0;
            if(!newer){
                updateStatus="Up to date (v"+version+" · latest "+tag+")";
            } else if(updateAssetUrl.isEmpty()){
#ifdef Q_OS_LINUX
                updateStatus="New release "+tag+" found, but no Linux desktop package is attached.";
#else
                updateStatus="New release "+tag+" found, but no Windows package is attached.";
#endif
            } else {
                updateAvailable=true;
                const QString mb=updateAssetSize>0?" ("+QString::number(updateAssetSize/1048576.0,'f',1)+" MB)":"";
                updateStatus="Update available: "+tag+mb;
            }
            emit changed();
        });
    }
    Q_INVOKABLE void installUpdate(){
        if(updateBusy||!updateAvailable||updateAssetUrl.isEmpty())return;
        updateBusy=true;updateExpectedSha.clear();updateProgress=0;emit updateProgressChanged();
        if(updateShaUrl.isEmpty()||!isTrustedUpdateUrl(QUrl(updateShaUrl))){
            startUpdateDownload();return;
        }
        updateStatus="Fetching checksum…";emit changed();
        QNetworkRequest req{QUrl(updateShaUrl)};
        req.setTransferTimeout(20000);
        req.setAttribute(QNetworkRequest::RedirectPolicyAttribute,QNetworkRequest::NoLessSafeRedirectPolicy);
        req.setRawHeader("User-Agent",("Fukidashi-Desktop/"+version).toUtf8());
        updateReply=network.get(req);
        connect(updateReply,&QNetworkReply::finished,this,[this]{
            auto r=updateReply.data();updateReply=nullptr;r->deleteLater();
            if(r->error()==QNetworkReply::OperationCanceledError){
                updateBusy=false;updateStatus="Update cancelled";emit changed();return;
            }
            if(r->error()==QNetworkReply::NoError){
                const auto text=QString::fromUtf8(r->readAll()).trimmed();
                const auto match=QRegularExpression("^[0-9a-fA-F]{64}").match(text);
                if(match.hasMatch())updateExpectedSha=match.captured(0).toLower();
            }
            startUpdateDownload();
        });
    }
    Q_INVOKABLE void cancelUpdate(){
        if(updateReply)updateReply->abort();
        else if(updateBusy){updateBusy=false;updateStatus="Update cancelled";cleanupUpdateTemp();emit changed();}
    }
    Q_INVOKABLE void openModels(){QDir().mkpath(modelRoot);QDesktopServices::openUrl(QUrl::fromLocalFile(modelRoot));}
    Q_INVOKABLE void selectModels(){
        if(busy)return;
        auto dir=QFileDialog::getExistingDirectory(nullptr,"Choose installed models root",modelRoot);
        if(dir.isEmpty())return;
        modelRoot=dir;prefs.setValue("modelsDir",dir);
        auto env=worker.processEnvironment();env.insert("FUKIDASHI_MODELS_DIR",dir);worker.setProcessEnvironment(env);scan();
    }
    Q_INVOKABLE void rescan(){if(!busy)scan();}
    Q_INVOKABLE void stopDownload(){packs.stop();}
    Q_INVOKABLE void manageModel(QString id,bool install){
        if(busy||id.isEmpty())return;
        if(id.startsWith("custom-")){removeCustomModel(id.mid(7));return;}
        for(auto item:onnxModels){
            auto p=item.toMap();
            if(p["id"].toString()!=id)continue;
            QString name=p["name"].toString();
            if(!install){
                auto title=(install?"Replace ":"Remove ")+name+"?";
                QString detail=p["description"].toString()+"\n\nThis affects all listed languages in "+modelRoot+
                    (install?". Existing package files will be replaced after verification.":". Package files will be permanently deleted. Projects are kept.");
                if(QMessageBox::question(nullptr,title,detail,QMessageBox::Yes|QMessageBox::No,QMessageBox::No)!=QMessageBox::Yes)return;
            }
            busy=true;operation="models";packId=id;packProgress=0;
            status=(install?"Downloading ":"Removing ")+name;emit changed();
            packs.begin(modelRoot,id,!install);return;
        }
    }
    Q_INVOKABLE void addCustomModel(){
        if(busy)return;
        const QString routes[]={"en","latin","han","korean"};
        const QString labels[]={"English","Latin languages","Chinese / Japanese","Korean"};
        QStringList choices;for(const auto &label:labels)choices<<label;
        bool ok=false;
        const QString routeLabel=QInputDialog::getItem(nullptr,"Add custom OCR model","Recognition route",choices,0,false,&ok);
        if(!ok)return;
        const int routeIndex=choices.indexOf(routeLabel);if(routeIndex<0)return;
        QString name=QInputDialog::getText(nullptr,"Add custom OCR model","Display name",QLineEdit::Normal,routeLabel,&ok).trimmed();
        if(!ok||name.isEmpty())return;
        const QString modelFile=QFileDialog::getOpenFileName(nullptr,"Choose ONNX recognition model",{},"ONNX models (*.onnx)");
        if(modelFile.isEmpty())return;
        const QString dictFile=QFileDialog::getOpenFileName(nullptr,"Choose UTF-8 CTC character dictionary",QFileInfo(modelFile).absolutePath(),"Text dictionaries (*.txt);;All files (*)");
        if(dictFile.isEmpty())return;
        QFileInfo modelInfo(modelFile),dictInfo(dictFile);
        if(!modelInfo.isFile()||modelInfo.suffix().compare("onnx",Qt::CaseInsensitive)!=0||modelInfo.size()<16||modelInfo.size()>1024LL*1024*1024||!dictInfo.isFile()||dictInfo.size()<1||dictInfo.size()>32LL*1024*1024){info("Choose a non-empty .onnx model (up to 1 GiB) and UTF-8 dictionary (up to 32 MiB)");return;}
        QFile dictionary(dictFile);
        if(!dictionary.open(QIODevice::ReadOnly)){info("Cannot read the dictionary");return;}
        const auto dictBytes=dictionary.readAll();
        if(dictBytes.contains('\0')||QString::fromUtf8(dictBytes).contains(QChar::ReplacementCharacter)){info("Dictionary must be plain UTF-8 text with one CTC character per line");return;}
        const QString route=routes[routeIndex];
        const auto previousModel=prefs.value("customOcr/"+route+"/model").toString();
        const auto previousDictionary=prefs.value("customOcr/"+route+"/dictionary").toString();
        if(!previousModel.isEmpty()&&QFileInfo(previousModel).isFile()&&
           QMessageBox::question(nullptr,"Replace active custom model?",
             "A custom model is already active for "+routeLabel+". The old custom copy will be removed if it is still an untouched Fukidashi import. The built-in model can be restored later by removing the custom model.",
             QMessageBox::Yes|QMessageBox::No,QMessageBox::No)!=QMessageBox::Yes)return;
        const QString routeDir=modelRoot+"/custom_ocr/"+route;
        if(!QDir().mkpath(routeDir)){info("Cannot create custom model directory: "+routeDir);return;}
        const QString uuid=QUuid::createUuid().toString(QUuid::WithoutBraces);
        auto stage=std::make_shared<QTemporaryDir>(routeDir+"/.import-XXXXXX");
        auto &staging=*stage;
        if(!staging.isValid()){info("Cannot create model import staging directory");return;}
        if(!QFile::copy(modelFile,staging.filePath("model.onnx"))||!QFile::copy(dictFile,staging.filePath("dictionary.txt"))){info("Could not copy both model files into the managed model folder");return;}
        QFile manifest(staging.filePath("model.json"));
        if(!manifest.open(QIODevice::WriteOnly)){info("Could not write model metadata");return;}
        manifest.write(QJsonDocument(QJsonObject{{"format","ppocr-ctc"},{"route",route},{"name",name}}).toJson(QJsonDocument::Compact));manifest.close();
        const QString destination=routeDir+"/"+uuid;
        activateImport=[this,stage,destination,route,name,previousModel,previousDictionary]{
        auto &staging=*stage;
        staging.setAutoRemove(false);
        if(!QDir().rename(staging.path(),destination)){staging.setAutoRemove(true);info("Could not publish the imported model");return;}
        const auto oldName=prefs.value("customOcr/"+route+"/name");
        const auto oldModel=prefs.value("customOcr/"+route+"/model");
        const auto oldDictionary=prefs.value("customOcr/"+route+"/dictionary");
        prefs.setValue("customOcr/"+route+"/name",name);
        prefs.setValue("customOcr/"+route+"/model",destination+"/model.onnx");
        prefs.setValue("customOcr/"+route+"/dictionary",destination+"/dictionary.txt");
        prefs.sync();
        if(prefs.status()!=QSettings::NoError){
            prefs.setValue("customOcr/"+route+"/name",oldName);
            prefs.setValue("customOcr/"+route+"/model",oldModel);
            prefs.setValue("customOcr/"+route+"/dictionary",oldDictionary);
            prefs.sync();QDir(destination).removeRecursively();
            info("Could not save model selection; previous model remains active");return;
        }
        bool retainedPrevious=false;
        const auto previousDirectory=ownedCustomModelDirectory(route,previousModel,previousDictionary);
        if(!previousDirectory.isEmpty()&&previousDirectory!=destination)
            retainedPrevious=!QDir(previousDirectory).removeRecursively();
        else if(!previousModel.isEmpty()&&previousModel!=destination+"/model.onnx")retainedPrevious=true;
        scan();info(name+" verified and active for the next OCR request"+(retainedPrevious?" · previous custom files were kept":""));
        };
        run({{"op","check_ctc"},{"folder",staging.path()}});
    }
    Q_INVOKABLE void removeCustomModel(QString route){
        if(busy)return;
        if(!QStringList{"en","latin","han","korean"}.contains(route))return;
        const auto modelPath=prefs.value("customOcr/"+route+"/model").toString();
        const auto dictPath=prefs.value("customOcr/"+route+"/dictionary").toString();
        if(modelPath.isEmpty()||dictPath.isEmpty())return;
        if(QMessageBox::question(nullptr,"Remove custom OCR model?","Remove the active custom model for "+route+"? The imported files will be deleted.",QMessageBox::Yes|QMessageBox::No,QMessageBox::No)!=QMessageBox::Yes)return;
        const auto directory=ownedCustomModelDirectory(route,modelPath,dictPath);
        if(directory.isEmpty()){info("Refusing to remove a model that is outside the managed folder or contains other files");return;}
        QDir owned(directory);
        if(!owned.removeRecursively()){info("Could not remove the custom model files");return;}
        prefs.remove("customOcr/"+route);prefs.sync();scan();info("Custom OCR model removed · built-in model restored");
    }
signals:
    void searchBatch(QStringList paths, int count, int reused, int threads, bool resumed);
    void searchProgress(int count,int reused);
    void linkSaved();
    void searchDone();
    void regionReady(QVariantMap result);
    void packProgressChanged();
    void updateProgressChanged();
    void inventoryChanged();
    void changed();
    void projectChanged();
    void projectOpened();
    void networkMessage(QString message);
    void healthResult(QString modelId,bool ok,QString message);
    void modelsFetched(QString url,QStringList ids);
};

int main(int argc,char **argv){
    qputenv("QT_QUICK_CONTROLS_STYLE","Basic");
    QApplication app(argc,argv);
    qInstallMessageHandler([](QtMsgType t,const QMessageLogContext &,const QString &m){
        if(t==QtWarningMsg||t==QtCriticalMsg||t==QtFatalMsg){
            QFile log(QCoreApplication::applicationDirPath()+"/ui.log");
            if(log.open(QIODevice::WriteOnly|QIODevice::Append))log.write(m.toUtf8()+'\n');
        }
    });
    app.setApplicationName("Fukidashi");
    app.setWindowIcon(QIcon(app.applicationDirPath()+"/fukidashi.png"));
    Backend backend;
    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty("backend",&backend);
    engine.load(QUrl::fromLocalFile(app.applicationDirPath()+"/ui/Main.qml"));
    if(engine.rootObjects().isEmpty())return 1;
    if(argc>1){
        auto path=app.arguments().at(1);
        if(path.endsWith(".fuki",Qt::CaseInsensitive))backend.openFuki(path);
        else backend.selectFolder(path);
    }
    return app.exec();
}
#include "main.moc"
