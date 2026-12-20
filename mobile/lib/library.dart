part of 'main.dart';

class ProjectLibrary extends ChangeNotifier {
  final Map<String, int> _recent = {};
  String? resume;
  bool scanning = false, paused = false;
  int _generation = 0;
  String get root => p.join(appDir.path, 'jobs');
  File get cache => File(p.join(appDir.path, 'cache', 'projects.json'));
  File get pending => File(p.join(appDir.path, 'pending.json'));
  List<String> get jobs =>
      _recent.keys.toList()..sort((a, b) => _recent[b]!.compareTo(_recent[a]!));
  String title(String job) => p.basename(job).split('--').first;
  bool owned(String path) =>
      p.dirname(p.normalize(path)) == root && p.basename(path) != '..';
  bool incomplete(String job) => File(p.join(job, '.pending')).existsSync();
  Future<void> load() async {
    if (await cache.exists()) {
      try {
        final index = jsonDecode(await cache.readAsString()) as Map;
        for (final e in index.entries) {
          final path = p.join(root, e.key as String);
          if (owned(path) && e.value is int) _recent[path] = e.value;
        }
      } on FormatException {
        await cache.delete();
      }
    }
    if (await pending.exists()) {
      final candidate = p.join(root, await pending.readAsString());
      if (owned(candidate) && incomplete(candidate)) resume = candidate;
    }
  }

  Future<void> _persist() async {
    final data = jsonEncode({
      for (final e in _recent.entries) p.basename(e.key): e.value,
    });
    final tmp = File('${cache.path}.tmp');
    await tmp.writeAsString(data, flush: true);
    await tmp.rename(cache.path);
  }

  Future<void> _writes = Future.value();
  Future<void> persist() {
    final op = _writes.then((_) => _persist());
    _writes = op.catchError((Object e) {
      debugPrint('Project index: $e');
    });
    return op;
  }

  Future<void> scan() async {
    if (scanning || paused) return;
    final generation = ++_generation;
    scanning = true;
    notifyListeners();
    try {
      final stale = _recent.keys.toSet();
      await for (final entity in Directory(root).list(followLinks: false)) {
        if (paused || generation != _generation) return;
        if (entity is! Directory) continue;
        final job = entity.path;
        final manifest = File(p.join(job, 'project.json'));
        if (!await manifest.exists()) continue;
        stale.remove(job);
        final stamp = (await manifest.lastModified()).millisecondsSinceEpoch;
        if (generation != _generation) return;
        if ((_recent[job] ?? 0) < stamp) {
          _recent[job] = stamp;
          notifyListeners();
        }
      }
      if (generation == _generation) {
        _recent.removeWhere(
          (key, _) =>
              stale.contains(key) &&
              !File(p.join(key, 'project.json')).existsSync(),
        );
        await persist();
      }
    } finally {
      if (generation == _generation) {
        scanning = false;
        notifyListeners();
      }
    }
  }

  void pause() {
    paused = !paused;
    if (paused) {
      _generation++;
      scanning = false;
      persist();
    } else {
      scan();
    }
    notifyListeners();
  }

  Future<void> clear() async {
    _generation++;
    scanning = false;
    _recent.clear();
    await persist();
    notifyListeners();
  }

  Future<void> touch(String job) async {
    if (!owned(job)) throw StateError('Project is outside Fukidashi storage.');
    _recent[job] = DateTime.now().millisecondsSinceEpoch;
    notifyListeners();
    await persist();
  }

  Future<void> register(String job, {required bool automatic}) async {
    if (!owned(job)) throw StateError('Invalid project directory');
    await File(p.join(job, '${title(job)}.fuki')).writeAsString(
      jsonEncode({
        'format': 'fukidashi/1',
        'project': 'project.json',
        'automatic': automatic,
        'mobile_job': p.basename(job),
      }),
      flush: true,
    );
    if (automatic) await setResume(job);
    await touch(job);
  }

  Future<void> setResume(String job) async {
    await File(
      p.join(job, '.pending'),
    ).writeAsString(settings.target, flush: true);
    await pending.writeAsString(p.basename(job), flush: true);
    resume = job;
    notifyListeners();
  }

  Future<void> complete(String job) async {
    final marker = File(p.join(job, '.pending'));
    if (await marker.exists()) await marker.delete();
    if (job == resume) {
      resume = null;
      if (await pending.exists()) await pending.delete();
    }
    await touch(job);
  }

  Future<String?> browse() async {
    final picked = await FilePicker.platform.pickFiles(
      type: FileType.any,
      withData: false,
    );
    if (picked == null) return null;
    final file = picked.files.single;
    if (!file.name.toLowerCase().endsWith('.fuki') ||
        file.size > 65536 ||
        file.path == null)
      throw Exception('Choose a .fuki project link.');
    final link = jsonDecode(await File(file.path!).readAsString());
    if (link is! Map || link['format'] != 'fukidashi/1')
      throw Exception('Invalid .fuki link.');
    final id = link['mobile_job'];
    if (id is String && p.basename(id) == id) {
      final job = p.join(root, id);
      if (owned(job) && await File(p.join(job, 'project.json')).exists())
        return job;
    }
    throw Exception(
      'This link needs its original project on this device. A .fuki link alone contains no pages.',
    );
  }
}

class ProjectList extends StatefulWidget {
  final Future<void> Function(String) onOpen, onResume;
  const ProjectList({super.key, required this.onOpen, required this.onResume});
  @override
  State<ProjectList> createState() => _Projects();
}

class _Projects extends State<ProjectList> {
  String search = '';
  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) library.scan();
    });
  }

  @override
  Widget build(BuildContext context) {
    final list = library.jobs
        .where(
          (e) => p.basename(e).toLowerCase().contains(search.toLowerCase()),
        )
        .toList();
    return Column(
      children: [
        Padding(
          padding: const EdgeInsets.all(16),
          child: Column(
            children: [
              Row(
                children: [
                  const Expanded(
                    child: Text(
                      'Projects',
                      style: TextStyle(
                        fontSize: 24,
                        fontWeight: FontWeight.bold,
                      ),
                    ),
                  ),
                  IconButton(
                    tooltip: 'Refresh',
                    onPressed: library.scanning || library.paused
                        ? null
                        : library.scan,
                    icon: const Icon(CupertinoIcons.refresh),
                  ),
                  TextButton(
                    onPressed: library.pause,
                    child: Text(library.paused ? 'Resume' : 'Pause'),
                  ),
                ],
              ),
              _gap,
              TextField(
                onChanged: (s) => setState(() => search = s),
                decoration: const InputDecoration(
                  prefixIcon: Icon(CupertinoIcons.search),
                  hintText: 'Search projects by name',
                ),
              ),
              _gap,
              Align(
                alignment: Alignment.centerLeft,
                child: Text(
                  '${library.scanning
                      ? "Scanning"
                      : library.paused
                      ? "Paused"
                      : "On this phone"}  ·  ${list.length} projects',
                  style: _sub,
                ),
              ),
            ],
          ),
        ),
        if (list.isEmpty)
          const Expanded(
            child: Center(child: Text('No matching projects', style: _sub)),
          )
        else
          Expanded(
            child: ListView.separated(
              padding: const EdgeInsets.symmetric(horizontal: 14),
              itemCount: list.length,
              separatorBuilder: (_, i) => const Divider(height: 1),
              itemBuilder: (_, i) {
                final job = list[i];
                final unfinished = library.incomplete(job);
                return ListTile(
                  tileColor: _panel,
                  leading: const Icon(CupertinoIcons.folder),
                  title: Text(
                    library.title(job),
                    overflow: TextOverflow.ellipsis,
                  ),
                  subtitle: Text(
                    unfinished
                        ? 'Translation paused'
                        : '${library.title(job)}.fuki',
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                  onTap: () => widget.onOpen(job),
                  trailing: TextButton(
                    onPressed: () =>
                        unfinished ? widget.onResume(job) : widget.onOpen(job),
                    child: Text(unfinished ? 'Resume' : 'Open'),
                  ),
                );
              },
            ),
          ),
        const Padding(
          padding: EdgeInsets.all(16),
          child: Text(
            'Projects stay in the app’s private storage. Open any result while the list refreshes.',
            style: _sub,
          ),
        ),
      ],
    );
  }
}

class CacheScreen extends StatelessWidget {
  const CacheScreen({super.key});
  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: const Text('Search cache')),
    body: ListenableBuilder(
      listenable: library,
      builder: (ctx, _) => ListView(
        padding: const EdgeInsets.all(16),
        children: [
          _card([
            Text('QA Editor  ·  ${library.jobs.length} projects'),
            _gap,
            const Text(
              'Clear search results and recent paths. Pages, models, settings and unfinished translations stay on this phone.',
              style: _sub,
            ),
            _gap,
            FilledButton.tonal(
              onPressed: library.pause,
              child: Text(library.paused ? 'Resume scan' : 'Pause scan'),
            ),
            _gap,
            FilledButton.tonal(
              onPressed: () async {
                await library.clear();
                if (ctx.mounted) _notice(ctx, 'Search cache cleared.');
              },
              style: FilledButton.styleFrom(
                backgroundColor: Colors.red.withValues(alpha: .12),
                foregroundColor: Colors.redAccent,
              ),
              child: const Text('Clear cache'),
            ),
          ]),
        ],
      ),
    ),
  );
}
