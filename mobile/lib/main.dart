import 'dart:async';
import 'dart:convert';
import 'dart:ffi' as ffi;
import 'dart:io';
import 'dart:ui' show instantiateImageCodec;
import 'dart:isolate';
import 'dart:math' as math;
import 'package:crypto/crypto.dart';
import 'package:ffi/ffi.dart';
import 'package:file_picker/file_picker.dart';
import 'package:flutter/cupertino.dart' hide RefreshCallback;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:path/path.dart' as p;
import 'package:path_provider/path_provider.dart';
import 'package:share_plus/share_plus.dart';
part 'bridge.dart';
part 'library.dart';
part 'editor.dart';
part 'preferences.dart';

const _blue = Color(0xff0886ff),
    _bg = Color(0xff1c1c1e),
    _panel = Color(0xff29292c),
    _muted = Color(0xffaaaab2);
late Directory appDir;
final library = ProjectLibrary();
void main() async {
  WidgetsFlutterBinding.ensureInitialized();
  appDir = await getApplicationSupportDirectory();
  for (final name in ['jobs', 'models', 'exports', 'temp', 'cache']) {
    await Directory(p.join(appDir.path, name)).create(recursive: true);
  }
  appDir = Directory(await appDir.resolveSymbolicLinks());
  await settings.load();
  await library.load();
  runApp(const Fukidashi());
}

class Fukidashi extends StatelessWidget {
  const Fukidashi({super.key});
  @override
  Widget build(BuildContext context) => MaterialApp(
    debugShowCheckedModeBanner: false,
    title: 'Fukidashi',
    theme: ThemeData.dark(useMaterial3: true).copyWith(
      colorScheme: const ColorScheme.dark(
        primary: _blue,
        secondary: _blue,
        secondaryContainer: Color(0xff3a3a3e),
        onSecondaryContainer: Colors.white,
        onPrimary: Colors.white,
        surface: _panel,
      ),
      scaffoldBackgroundColor: _bg,
      cardColor: _panel,
      dividerColor: Colors.white12,
      appBarTheme: const AppBarTheme(
        backgroundColor: _bg,
        foregroundColor: Colors.white,
        centerTitle: true,
        titleTextStyle: TextStyle(
          fontSize: 17,
          fontWeight: FontWeight.w600,
          color: Colors.white,
        ),
      ),
      drawerTheme: const DrawerThemeData(
        backgroundColor: Color(0xff242427),
        shape: RoundedRectangleBorder(),
      ),
      filledButtonTheme: FilledButtonThemeData(
        style: FilledButton.styleFrom(
          minimumSize: const Size(0, 46),
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(11),
          ),
        ),
      ),
      inputDecorationTheme: InputDecorationTheme(
        filled: true,
        fillColor: Colors.white.withValues(alpha: .06),
        border: OutlineInputBorder(
          borderRadius: BorderRadius.circular(10),
          borderSide: BorderSide.none,
        ),
        isDense: true,
      ),
      bottomSheetTheme: const BottomSheetThemeData(
        backgroundColor: _panel,
        showDragHandle: true,
      ),
    ),
    home: const TranslationHome(),
  );
}

void _notice(BuildContext context, Object error) {
  if (!context.mounted) return;
  ScaffoldMessenger.of(context)
    ..hideCurrentSnackBar()
    ..showSnackBar(SnackBar(content: Text(error.toString())));
}

Widget _card(List<Widget> children) => Container(
  margin: const EdgeInsets.only(bottom: 14),
  padding: const EdgeInsets.all(15),
  decoration: BoxDecoration(
    color: _panel,
    borderRadius: BorderRadius.circular(16),
    border: Border.all(color: Colors.white.withValues(alpha: .045)),
  ),
  child: Material(
    type: MaterialType.transparency,
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: children,
    ),
  ),
);
const _gap = SizedBox(height: 12);
const _sub = TextStyle(color: _muted, fontSize: 13, height: 1.4);
Widget _logo(double size) =>
    Image.asset('assets/fukidashi.png', height: size, width: size);

class TranslationHome extends StatefulWidget {
  const TranslationHome({super.key});
  @override
  State<TranslationHome> createState() => _Home();
}

class _Home extends State<TranslationHome> {
  String? folder;
  int count = 0;
  bool busy = false;
  String status = 'Choose an image folder';
  double? progress;
  bool projects = false;
  bool _checkedModels = false;
  List<String> _localGgufs = [];
  String? _selectedLocal;

  Future<void> _refreshLocalGgufs() async {
    try {
      final dir = Directory(p.join(appDir.path, 'models', 'translation'));
      if (!await dir.exists()) {
        if (mounted && _localGgufs.isNotEmpty) {
          setState(() {
            _localGgufs = [];
            _selectedLocal = null;
          });
        }
        return;
      }
      final found = <String>[];
      await for (final entry in dir.list(followLinks: false)) {
        if (entry is File && entry.path.toLowerCase().endsWith('.gguf')) {
          found.add(p.basename(entry.path));
        }
      }
      found.sort();
      if (mounted) {
        setState(() {
          _localGgufs = found;
          if (_selectedLocal != null && !found.contains(_selectedLocal)) {
            _selectedLocal = null;
          }
        });
      }
    } catch (_) {}
  }

  @override
  void initState() {
    super.initState();
    if (!Platform.environment.containsKey('FLUTTER_TEST')) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        _refreshLocalGgufs();
        _checkModelsOnce();
      });
    }
  }

  Future<void> _checkModelsOnce() async {
    if (_checkedModels || !mounted) return;
    _checkedModels = true;
    try {
      final raw =
          (jsonDecode(await rootBundle.loadString('assets/catalog.json'))
                  as List)
              .cast<Map>();
      final missingCore = <String>[];
      var hasAnyOcr = false;
      const coreIds = {
        'comic-detector-v4',
        'osd-script-detection',
        'ppocr-v5-text-detection',
        'lama-manga',
      };
      for (final entry in raw) {
        final id = entry['id'] as String? ?? '';
        final files = (entry['files'] as List? ?? const []).cast<Map>();
        var present = files.isNotEmpty;
        for (final f in files) {
          final file = File(p.join(appDir.path, 'models', f['path'] as String));
          if (!await file.exists() || await file.length() != f['size']) {
            present = false;
            break;
          }
        }
        if (coreIds.contains(id) && !present) missingCore.add(id);
        if (entry['category'] == 'OCR' &&
            id != 'baberu' &&
            id != 'hayai' &&
            present) {
          hasAnyOcr = true;
        }
      }
      if (!mounted || (missingCore.isEmpty && hasAnyOcr)) return;
      final goDownload = await showDialog<bool>(
        context: context,
        builder: (ctx) => AlertDialog(
          title: const Text('No models downloaded yet'),
          content: const Text(
            'New here, or forgot to grab the models? Tap below to auto-download everything you need for your manga language.',
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(ctx, false),
              child: const Text('Later'),
            ),
            FilledButton.icon(
              onPressed: () => Navigator.pop(ctx, true),
              icon: const Icon(Icons.download_for_offline_outlined, size: 18),
              label: const Text('Auto download'),
            ),
          ],
        ),
      );
      if (goDownload == true && mounted) {
        go(const ModelsScreen(autoInstallEssentials: true));
      }
    } catch (_) {
      // Never block app launch if the catalog check fails.
    }
  }

  void go(Widget screen) => Navigator.of(
    context,
  ).push(MaterialPageRoute(builder: (_) => screen)).then((_) => _refreshLocalGgufs());
  Future<void> select() async {
    final mode = await showModalBottomSheet<String>(
      context: context,
      builder: (ctx) => SafeArea(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            ListTile(
              leading: const Icon(Icons.photo_library_outlined),
              title: const Text('Pick from Gallery (Easy)'),
              subtitle: const Text('Visual photo picker — tap pages directly'),
              onTap: () => Navigator.pop(ctx, 'gallery'),
            ),
            ListTile(
              leading: const Icon(CupertinoIcons.folder),
              title: const Text('Choose folder (Manual)'),
              subtitle: const Text('Import an entire chapter folder'),
              onTap: () => Navigator.pop(ctx, 'folder'),
            ),
            ListTile(
              leading: const Icon(CupertinoIcons.photo_on_rectangle),
              title: const Text('Select page files (Manual)'),
              subtitle: const Text('Browse raw image files'),
              onTap: () => Navigator.pop(ctx, 'files'),
            ),
          ],
        ),
      ),
    );
    if (mode == null || !mounted) return;
    setState(() {
      busy = true;
      status = 'Reading pages…';
      progress = null;
    });
    try {
      final selected = await stagePages(mode);
      if (selected == null) {
        status = 'Selection cancelled';
        return;
      }
      final previous = folder;
      folder = selected.path;
      count = selected.count;
      status = '$count pages ready';
      if (previous != null) await discardStage(previous);
    } catch (e) {
      status = e.toString();
    } finally {
      if (mounted) setState(() => busy = false);
    }
  }

  void event(Map<String, dynamic> e) {
    if (!mounted) return;
    if (e['status'] is String)
      setState(() {
        status = e['status'];
        final m = RegExp(r'Page (\d+)/(\d+)').firstMatch(status);
        if (m != null) progress = (int.parse(m[1]!) - 1) / int.parse(m[2]!);
      });
  }

  Future<bool> _hasLocalMtModel() async {
    final dir = Directory(p.join(appDir.path, 'models', 'translation'));
    if (!await dir.exists()) return false;
    await for (final entry in dir.list(followLinks: false)) {
      if (entry is File && entry.path.toLowerCase().endsWith('.gguf')) {
        return true;
      }
    }
    return false;
  }

  Future<void> prepare(bool automatic, {String? resume}) async {
    if (busy || (resume == null && folder == null)) return;
    final request = Map<String, dynamic>.from(settings.request);
    final useLocal =
        _selectedLocal != null && _localGgufs.contains(_selectedLocal);
    if (useLocal) {
      request['endpoint'] = '';
      request['key'] = '';
      request['model'] = _selectedLocal!;
    }
    final hasApi =
        (request['model'] ?? '').isNotEmpty &&
        (request['endpoint'] ?? '').isNotEmpty;
    if (automatic && !useLocal && !hasApi && !await _hasLocalMtModel()) {
      _notice(
        context,
        'Pick an API model or download an offline GGUF in Models → Translation.',
      );
      go(ServicesScreen());
      return;
    }
    setState(() {
      busy = true;
      projects = false;
      status = 'Preparing chapter…';
      progress = null;
    });
    try {
      var job = resume;
      if (job == null) {
        final staged = folder!;
        final result = await core({
          'op': 'prepare',
          'folder': staged,
          'automatic': false,
        }, onEvent: event);
        job = result['job'] as String;
        await library.register(job, automatic: automatic);
        folder = null;
        count = 0;
        await discardStage(staged);
      }
      if (automatic) {
        final marker = File(p.join(job, '.pending'));
        if (await marker.exists() &&
            (await marker.readAsString()) != settings.target) {
          throw Exception(
            'Resume with the original language: ${await marker.readAsString()}',
          );
        }
        await library.setResume(job);
        await core({
          ...request,
          'op': 'prepare',
          'folder': job,
          'automatic': true,
        }, onEvent: event);
        await library.complete(job);
      }
      status = 'Chapter ready';
      progress = 1;
      if (mounted) await openEditor(job);
    } catch (e) {
      status = e.toString();
    } finally {
      if (mounted) setState(() => busy = false);
    }
  }

  Future<void> openEditor(String job) async {
    await library.touch(job);
    if (mounted)
      await Navigator.push(
        context,
        MaterialPageRoute(builder: (_) => QaEditor(job: job)),
      );
    if (mounted) setState(() {});
  }

  Future<void> browse() async {
    try {
      final job = await library.browse();
      if (job != null) await openEditor(job);
    } catch (e) {
      if (mounted) _notice(context, e);
    }
  }

  Widget drawer() {
    Widget link(
      IconData icon,
      String text, {
      Widget Function()? screen,
      bool qa = false,
    }) {
      final selected = screen == null && projects == qa;
      return ListTile(
        leading: Icon(icon, size: 21),
        title: Text(text),
        dense: true,
        selected: selected,
        selectedColor: Colors.white,
        selectedTileColor: _blue,
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(11)),
        onTap: () {
          Navigator.pop(context);
          if (screen != null) {
            go(screen());
          } else {
            setState(() => projects = qa);
          }
        },
      );
    }

    return Drawer(
      width: math.min(310.0, MediaQuery.sizeOf(context).width * .82),
      child: SafeArea(
        child: ListView(
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 30),
          children: [
            Row(
              children: [
                _logo(44),
                const SizedBox(width: 10),
                const Flexible(
                  child: FittedBox(
                    fit: BoxFit.scaleDown,
                    child: Text(
                      'Fukidashi',
                      style: TextStyle(
                        fontSize: 25,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ),
                ),
              ],
            ),
            const SizedBox(height: 30),
            link(CupertinoIcons.globe, 'Translate'),
            link(CupertinoIcons.pencil_outline, 'QA Editor', qa: true),
            const Divider(height: 32),
            const Padding(
              padding: EdgeInsets.only(left: 16, bottom: 8),
              child: Text('SETTINGS', style: _sub),
            ),
            link(
              CupertinoIcons.slider_horizontal_3,
              'API & Models',
              screen: () => ServicesScreen(),
            ),
            link(
              CupertinoIcons.arrow_clockwise,
              'Updates',
              screen: () => UpdatesScreen(),
            ),
            link(CupertinoIcons.cube, 'Models', screen: () => ModelsScreen()),
            link(
              CupertinoIcons.globe,
              'Language',
              screen: () => LanguageScreen(),
            ),
            link(
              CupertinoIcons.search,
              'Search cache',
              screen: () => const CacheScreen(),
            ),
          ],
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: Listenable.merge([settings, library]),
    builder: (ctx, _) {
      final model = settings.model;
      return Scaffold(
        drawer: busy ? null : drawer(),
        appBar: AppBar(
          leadingWidth: 46,
          titleSpacing: 0,
          title: projects
              ? const Text('QA Editor')
              : Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    _logo(26),
                    const SizedBox(width: 5),
                    const Flexible(
                      child: Text('Fukidashi', overflow: TextOverflow.ellipsis),
                    ),
                  ],
                ),
          centerTitle: projects,
          actions: [
            if (!projects)
              TextButton(
                onPressed: !busy && library.resume != null
                    ? () => prepare(true, resume: library.resume)
                    : null,
                child: const Text('Resume'),
              ),
            TextButton(
              onPressed: busy
                  ? null
                  : projects
                  ? browse
                  : () => setState(() => projects = true),
              child: Text(projects ? 'Browse .fuki' : 'Open'),
            ),
          ],
        ),
        body: SafeArea(
          child: projects
              ? ProjectList(
                  onOpen: openEditor,
                  onResume: (v) => prepare(true, resume: v),
                )
              : Center(
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 620),
                    child: ListView(
                      padding: const EdgeInsets.fromLTRB(16, 12, 16, 30),
                      children: [
                        _card([
                          const Row(
                            children: [
                              Icon(CupertinoIcons.folder, size: 21),
                              SizedBox(width: 9),
                              Text(
                                'Source Folder',
                                style: TextStyle(
                                  fontWeight: FontWeight.w600,
                                  fontSize: 17,
                                ),
                              ),
                            ],
                          ),
                          _gap,
                          Text(
                            folder == null
                                ? 'Choose a folder of PNG, JPEG or WebP pages.'
                                : '${p.basename(folder!)}  ·  $count pages',
                            style: _sub,
                          ),
                          _gap,
                          FilledButton.tonalIcon(
                            onPressed: busy ? null : select,
                            icon: const Icon(
                              CupertinoIcons.folder_open,
                              size: 19,
                            ),
                            label: const Text('Choose Folder…'),
                          ),
                        ]),
                        _card([
                          const Text('Active Model'),
                          _gap,
                          if (settings.modelIds.isEmpty && _localGgufs.isEmpty)
                            OutlinedButton(
                              onPressed: busy
                                  ? null
                                  : () => go(ServicesScreen()),
                              child: const Text('Configure API & Models'),
                            )
                          else
                            DropdownButtonFormField<String>(
                              key: ValueKey(
                                _selectedLocal != null
                                    ? 'local:$_selectedLocal'
                                    : model,
                              ),
                              isExpanded: true,
                              initialValue: _selectedLocal != null &&
                                      _localGgufs.contains(_selectedLocal)
                                  ? 'local:$_selectedLocal'
                                  : (settings.modelIds.contains(model)
                                        ? model
                                        : (_localGgufs.isNotEmpty
                                              ? 'local:${_localGgufs.first}'
                                              : null)),
                              items: [
                                ...settings.modelIds.toSet().map(
                                  (v) => DropdownMenuItem(
                                    value: v,
                                    child: Text(
                                      v,
                                      overflow: TextOverflow.ellipsis,
                                    ),
                                  ),
                                ),
                                ..._localGgufs.map(
                                  (f) => DropdownMenuItem(
                                    value: 'local:$f',
                                    child: Text(
                                      'Offline · ${f.replaceAll(RegExp(r'\.gguf$', caseSensitive: false), '')}',
                                      overflow: TextOverflow.ellipsis,
                                    ),
                                  ),
                                ),
                              ],
                              onChanged: busy
                                  ? null
                                  : (v) {
                                      if (v == null) return;
                                      if (v.startsWith('local:')) {
                                        setState(
                                          () => _selectedLocal = v.substring(6),
                                        );
                                      } else {
                                        setState(() => _selectedLocal = null);
                                        settings.model = v;
                                        settings.save();
                                      }
                                    },
                            ),
                          _gap,
                          const Text('Target Language'),
                          _gap,
                          ListTile(
                            shape: RoundedRectangleBorder(
                              borderRadius: BorderRadius.circular(10),
                            ),
                            tileColor: Colors.white.withValues(alpha: .05),
                            dense: true,
                            leading: const Icon(CupertinoIcons.globe),
                            title: Text(settings.target),
                            trailing: const Icon(
                              CupertinoIcons.chevron_down,
                              size: 16,
                            ),
                            onTap: busy ? null : () => go(LanguageScreen()),
                          ),
                          _gap,
                          Row(
                            children: [
                              Expanded(
                                child: FilledButton.icon(
                                  onPressed: busy || folder == null
                                      ? null
                                      : () => prepare(true),
                                  icon: const Icon(Icons.translate, size: 18),
                                  label: const Text('Translate'),
                                ),
                              ),
                              const SizedBox(width: 8),
                              Expanded(
                                child: FilledButton.tonal(
                                  onPressed: busy || folder == null
                                      ? null
                                      : () => prepare(false),
                                  child: const Text('Manual Mode'),
                                ),
                              ),
                            ],
                          ),
                        ]),
                        _card([
                          Text(status, style: const TextStyle(height: 1.4)),
                          if (busy || progress != null) ...[
                            _gap,
                            LinearProgressIndicator(
                              value: progress,
                              borderRadius: BorderRadius.circular(5),
                            ),
                          ],
                          if (busy)
                            const Padding(
                              padding: EdgeInsets.only(top: 8),
                              child: Text(
                                'Keep the app open. Completed pages are saved.',
                                style: _sub,
                              ),
                            ),
                        ]),
                        _card([
                          Row(
                            children: [
                              const Expanded(child: Text('CPU threads')),
                              Text(
                                settings.threads == 0
                                    ? 'Auto (${autoThreads()})'
                                    : '${settings.threads}',
                              ),
                              for (final step in [-1, 1])
                                IconButton(
                                  onPressed: busy
                                      ? null
                                      : () {
                                          settings.threads =
                                              (settings.threads + step).clamp(
                                                0,
                                                Platform.numberOfProcessors,
                                              );
                                          settings.save();
                                        },
                                  icon: Icon(
                                    step < 0
                                        ? CupertinoIcons.minus
                                        : CupertinoIcons.plus,
                                    size: 18,
                                  ),
                                ),
                            ],
                          ),
                          CheckboxListTile(
                            contentPadding: EdgeInsets.zero,
                            controlAffinity: ListTileControlAffinity.leading,
                            value: settings.keepWarm,
                            title: const Text('Keep OCR loaded'),
                            onChanged: busy
                                ? null
                                : (v) {
                                    settings.keepWarm = v!;
                                    settings.save();
                                  },
                          ),
                          Row(
                            children: [
                              Flexible(
                                child: Text(
                                  'Sensitivity ${settings.sensitivity}%',
                                ),
                              ),
                              Expanded(
                                child: Slider(
                                  min: 0,
                                  max: 100,
                                  value: settings.sensitivity.toDouble(),
                                  onChanged: busy
                                      ? null
                                      : (v) => setState(
                                          () =>
                                              settings.sensitivity = v.round(),
                                        ),
                                  onChangeEnd: (_) => settings.save(),
                                ),
                              ),
                            ],
                          ),
                          Text(
                            (settings.request['key'] ?? '').toString().isEmpty
                                ? 'No API key selected'
                                : '●  Key stored on this device',
                            style: _sub,
                          ),
                        ]),
                      ],
                    ),
                  ),
                ),
        ),
      );
    },
  );
}
