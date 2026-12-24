part of 'main.dart';

const _device = MethodChannel('dev.yuukitake.fukidashi/files');
typedef _Call = ffi.Pointer<Utf8> Function(ffi.Pointer<Utf8>);
typedef _Drop = ffi.Void Function(ffi.Pointer<Utf8>);
int autoThreads() => math.max(1, math.min(8, Platform.numberOfProcessors - 1));

String _invoke(String input) {
  final lib = Platform.isIOS
      ? ffi.DynamicLibrary.process()
      : ffi.DynamicLibrary.open('libfukidashi_mobile_native.so');
  final call = lib.lookupFunction<_Call, _Call>('fuki_run');
  final free = lib.lookupFunction<_Drop, void Function(ffi.Pointer<Utf8>)>(
    'fuki_free',
  );
  final arg = input.toNativeUtf8();
  try {
    final out = call(arg);
    if (out == ffi.nullptr)
      throw StateError('Native engine returned no response');
    try {
      return out.toDartString();
    } finally {
      free(out);
    }
  } finally {
    malloc.free(arg);
  }
}

// Keeping the closure out of core() avoids capturing widget callbacks and timers.
Future<String> _worker(String request) => Isolate.run(() => _invoke(request));

Future<Map<String, dynamic>> core(
  Map<String, dynamic> req, {
  void Function(Map<String, dynamic>)? onEvent,
}) async {
  final file = File(
    p.join(
      appDir.path,
      'temp',
      '${DateTime.now().microsecondsSinceEpoch}.events',
    ),
  );
  final env = <String, String>{
    'FUKIDASHI_STORAGE_ROOT': appDir.path,
    'FUKIDASHI_MODELS_DIR': p.join(appDir.path, 'models'),
    'FUKIDASHI_JOBS_ROOT': p.join(appDir.path, 'jobs'),
    'FUKIDASHI_CACHE_DIR': p.join(appDir.path, 'cache'),
    'FUKIDASHI_TEMP_DIR': p.join(appDir.path, 'temp'),
    'FUKIDASHI_EXPORTS_DIR': p.join(appDir.path, 'exports'),
    'FUKIDASHI_PROVIDER': 'cpu',
    if (Platform.isAndroid) 'FUKIDASHI_FONT_DIRS': '/system/fonts',
    if (Platform.isIOS) 'FUKIDASHI_FONT_DIRS': '/System/Library/Fonts',
    'FUKIDASHI_ORT_THREADS':
        '${settings.threads == 0 ? autoThreads() : settings.threads}',
    'FUKIDASHI_RETAIN_STAGE_SESSIONS': settings.keepWarm ? '1' : '0',
    'FUKIDASHI_SESSION_RECYCLE_PAGES': settings.keepWarm ? '0' : '1',
    'FUKIDASHI_OCR_SENSITIVITY': '${settings.sensitivity / 100}',
    ...settings.customEnv,
  };
  final ort = await _device.invokeMethod<String>('ortPath');
  if (ort != null && ort.isNotEmpty) env['ORT_DYLIB_PATH'] = ort;
  if (Platform.isAndroid) {
    final llama = await _device.invokeMethod<String>('llamaServerPath');
    if (llama != null && llama.isNotEmpty) env['FUKIDASHI_LLAMA_SERVER'] = llama;
  }
  final input = jsonEncode({
    ...req,
    '_env': env,
    if (onEvent != null) '_events': file.path,
  });
  var cursor = 0;
  bool reading = false;
  Timer? poll;
  if (onEvent != null) {
    poll = Timer.periodic(const Duration(milliseconds: 350), (_) async {
      if (reading) return;
      reading = true;
      try {
        if (!await file.exists()) return;
        final bytes = await file.readAsBytes();
        final end = bytes.lastIndexOf(10) + 1;
        if (end <= cursor) return;
        final lines = utf8.decode(bytes.sublist(cursor, end)).split('\n');
        cursor = end;
        for (final line in lines.where((l) => l.isNotEmpty)) {
          onEvent(jsonDecode(line) as Map<String, dynamic>);
        }
      } on FileSystemException catch (e) {
        if (poll?.isActive == true)
          debugPrint('Progress unavailable: ${e.osError?.errorCode}');
      } finally {
        reading = false;
      }
    });
  }
  try {
    final res = jsonDecode(await _worker(input)) as Map<String, dynamic>;
    if (res['ok'] != true) throw Exception(res['error'] ?? 'Operation failed');
    return res;
  } finally {
    poll?.cancel();
    if (await file.exists()) await file.delete();
  }
}

Future<void> exportChapter(BuildContext context, String job) async {
  final choice = await showModalBottomSheet<String>(
    context: context,
    builder: (sheet) => SafeArea(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          const Text(
            'Approve & Export',
            style: TextStyle(fontWeight: FontWeight.bold, fontSize: 18),
          ),
          _gap,
          for (final opt in [
            ('cbz', 'CBZ', 'Numbered pages for comic readers'),
            ('pdf', 'PDF', 'One image per page'),
            ('both', 'CBZ + PDF', 'Share both files together'),
            ('zip', 'ZIP', 'Pages and project manifest'),
          ])
            ListTile(
              title: Text(opt.$2),
              subtitle: Text(opt.$3),
              trailing: const Icon(CupertinoIcons.chevron_right, size: 16),
              onTap: () => Navigator.pop(sheet, opt.$1),
            ),
        ],
      ),
    ),
  );
  if (choice == null || !context.mounted) return;
  final nav = Navigator.of(context, rootNavigator: true);
  final dialog = DialogRoute<void>(
    context: context,
    barrierDismissible: false,
    builder: (_) => const PopScope(
      canPop: false,
      child: AlertDialog(
        content: Row(
          children: [
            CupertinoActivityIndicator(),
            SizedBox(width: 16),
            Text('Exporting chapter…'),
          ],
        ),
      ),
    ),
  );
  nav.push(dialog);
  try {
    final out = await Directory(
      p.join(appDir.path, 'exports'),
    ).createTemp('chapter-');
    final name = p.basename(job).split('--').first;
    final result = await core({
      'op': 'export',
      'job': job,
      'format': choice,
      'destination': p.join(
        out.path,
        '$name.${choice == "both" ? "cbz" : choice}',
      ),
    });
    final files = (result['exports'] as List)
        .cast<String>()
        .map((s) => XFile(s))
        .toList();
    if (dialog.isActive) nav.removeRoute(dialog);
    if (!context.mounted) return;
    final area = context.findRenderObject() as RenderBox?;
    await SharePlus.instance.share(
      ShareParams(
        files: files,
        title: name,
        sharePositionOrigin: area == null
            ? null
            : area.localToGlobal(Offset.zero) & area.size,
      ),
    );
  } catch (e) {
    if (context.mounted) _notice(context, e);
  } finally {
    if (dialog.isActive) nav.removeRoute(dialog);
  }
}

const _pageExt = {'.png', '.jpg', '.jpeg', '.webp'};
Future<void> discardStage(String path) async {
  final base = p.join(appDir.path, 'temp');
  final dir = Directory(path);
  if (p.dirname(p.dirname(path)) == base &&
      p.basename(p.dirname(path)).startsWith('import-') &&
      await dir.exists()) {
    await dir.parent.delete(recursive: true);
  }
}

Future<({String path, int count})?> stagePages(String mode) async {
  final temp = await Directory(
    p.join(appDir.path, 'temp'),
  ).createTemp('import-');
  bool keep = false;
  try {
    late Directory dir;
    if (mode == 'folder' && (Platform.isAndroid || Platform.isIOS)) {
      final imported = await _device.invokeMethod<String>('importFolder', {
        'parent': temp.path,
      });
      if (imported == null) return null;
      dir = Directory(imported);
    } else if (mode == 'folder') {
      final path = await FilePicker.platform.getDirectoryPath();
      if (path == null) return null;
      dir = await Directory(p.join(temp.path, p.basename(path))).create();
      await for (final item in Directory(path).list(followLinks: false)) {
        if (item is File &&
            _pageExt.contains(p.extension(item.path).toLowerCase()))
          await item.copy(p.join(dir.path, p.basename(item.path)));
      }
    } else if (mode == 'gallery') {
      final result = await FilePicker.platform.pickFiles(
        type: FileType.image,
        allowMultiple: true,
        withData: false,
      );
      if (result == null) return null;
      dir = await Directory(p.join(temp.path, 'Gallery')).create();
      var idx = 1;
      for (final item in result.files) {
        if (item.path == null) continue;
        final ext = p.extension(item.name).toLowerCase();
        final safeExt = _pageExt.contains(ext) ? ext : '.png';
        final dst = p.join(
          dir.path,
          '${idx.toString().padLeft(4, '0')}$safeExt',
        );
        await File(item.path!).copy(dst);
        idx++;
      }
    } else {
      final result = await FilePicker.platform.pickFiles(
        type: FileType.custom,
        allowedExtensions: ['jpg', 'jpeg', 'webp', 'png'],
        allowMultiple: true,
        withData: false,
      );
      if (result == null) return null;
      dir = await Directory(p.join(temp.path, 'Chapter')).create();
      for (final item in result.files) {
        final name = p.basename(item.name);
        if (!_pageExt.contains(p.extension(name).toLowerCase())) continue;
        final dst = p.join(dir.path, name);
        if (await File(dst).exists())
          throw Exception('Duplicate page name: $name');
        if (item.path == null) throw Exception('Cannot read $name');
        await File(item.path!).copy(dst);
      }
    }
    final count = await dir
        .list(followLinks: false)
        .where(
          (f) =>
              f is File && _pageExt.contains(p.extension(f.path).toLowerCase()),
        )
        .length;
    if (count == 0) throw Exception('No supported pages found.');
    keep = true;
    return (path: dir.path, count: count);
  } finally {
    if (!keep) await temp.delete(recursive: true);
  }
}
