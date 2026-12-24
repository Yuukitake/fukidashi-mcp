package dev.yuukitake.fukidashi

import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.provider.Settings
import androidx.core.content.FileProvider
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel
import java.io.File
import kotlin.concurrent.thread

class MainActivity : FlutterActivity() {
    private var picker: Pair<File, MethodChannel.Result>? = null

    override fun configureFlutterEngine(engine: FlutterEngine) {
        super.configureFlutterEngine(engine)
        MethodChannel(engine.dartExecutor.binaryMessenger, "dev.yuukitake.fukidashi/files")
            .setMethodCallHandler { call, reply ->
                when (call.method) {
                    "ortPath" -> reply.success(File(applicationInfo.nativeLibraryDir, "libonnxruntime.so").path)
                    "llamaServerPath" -> {
                        val server = File(applicationInfo.nativeLibraryDir, "libllama_server.so")
                        reply.success(if (server.isFile) server.path else "")
                    }
                    "canInstallPackages" -> {
                        val allowed = Build.VERSION.SDK_INT < Build.VERSION_CODES.O ||
                            packageManager.canRequestPackageInstalls()
                        reply.success(allowed)
                    }
                    "installApk" -> {
                        val rawPath = call.argument<String>("path") ?: ""
                        val updatesDir = File(cacheDir, "updates").canonicalFile
                        val apk = File(rawPath).canonicalFile
                        if (!apk.isFile || apk.parentFile != updatesDir ||
                            !apk.name.endsWith(".apk", ignoreCase = true)) {
                            reply.error("update", "Invalid update package path", null)
                        } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
                            !packageManager.canRequestPackageInstalls()) {
                            try {
                                val intent = Intent(
                                    Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                                    Uri.parse("package:$packageName")
                                ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                                startActivity(intent)
                                reply.success("permission_required")
                            } catch (e: Exception) {
                                reply.error("update", e.message, null)
                            }
                        } else {
                            try {
                                val contentUri = FileProvider.getUriForFile(
                                    this, "$packageName.fileprovider", apk
                                )
                                val intent = Intent(Intent.ACTION_VIEW)
                                    .setDataAndType(contentUri, "application/vnd.android.package-archive")
                                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                                startActivity(intent)
                                reply.success("started")
                            } catch (e: Exception) {
                                reply.error("update", e.message, null)
                            }
                        }
                    }
                    "importFolder" -> {
                        val parent = File(call.argument<String>("parent") ?: "").canonicalFile
                        if (picker != null || parent.parentFile != File(filesDir, "temp").canonicalFile ||
                            !parent.name.startsWith("import-") || !parent.isDirectory) {
                            reply.error("folder", "Invalid import directory or picker in use", null)
                        } else {
                            picker = parent to reply
                            try {
                                startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)
                                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), 8421)
                            } catch (e: Exception) {
                                picker = null
                                reply.error("folder", e.message, null)
                            }
                        }
                    }
                    else -> reply.notImplemented()
                }
            }
    }

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        if (requestCode != 8421) {
            super.onActivityResult(requestCode, resultCode, data)
            return
        }
        val (parent, reply) = picker ?: return
        picker = null
        val uri = data?.data
        if (resultCode != RESULT_OK || uri == null) {
            reply.success(null)
            return
        }
        thread(name = "fuki-folder-import") {
            try {
                val target = importTree(uri, parent)
                runOnUiThread { reply.success(target.path) }
            } catch (e: Exception) {
                runOnUiThread { reply.error("import", e.message ?: "Cannot read this folder", null) }
            }
        }
    }

    // Copy only direct image children while the picker grant is valid.
    private fun importTree(tree: Uri, parent: File): File {
        val id = DocumentsContract.getTreeDocumentId(tree)
        val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, id)
        val title = id.substringAfterLast('/').substringAfterLast(':')
            .replace(Regex("[^\\p{L}\\p{N} _.-]"), "_").trim(' ', '.').take(64)
        val target = File(parent, title.ifBlank { "Chapter" })
        check(target.mkdir()) { "Cannot prepare temporary folder" }
        val columns = arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE)
        val list = contentResolver.query(children, columns, null, null, null)
            ?: error("Cannot read directory")
        list.use { cursor ->
            while (cursor.moveToNext()) {
                val name = cursor.getString(1) ?: continue
                if (cursor.getString(2) == Document.MIME_TYPE_DIR ||
                    name.substringAfterLast('.', "").lowercase() !in setOf("png", "jpg", "jpeg", "webp")) continue
                val dest = File(target, name)
                require(dest.canonicalFile.parentFile == target && dest.createNewFile()) { "Invalid or duplicate page name" }
                val src = DocumentsContract.buildDocumentUriUsingTree(tree, cursor.getString(0))
                val stream = contentResolver.openInputStream(src) ?: error("Cannot open page")
                stream.use { input -> dest.outputStream().use { output -> input.copyTo(output) } }
            }
        }
        return target
    }
}
