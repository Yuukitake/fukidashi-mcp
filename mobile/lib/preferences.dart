part of 'main.dart';

const _prefsFile = 'settings.json';
const _releaseUrl =
    'https://api.github.com/repos/Yuukitake/fukidashi-mcp/releases/latest';

final settings = Settings();

class Settings extends ChangeNotifier {
  final FlutterSecureStorage _vault = const FlutterSecureStorage();
  final List<Map<String, dynamic>> services = [];
  String activeServiceId = '';
  String target = 'Vietnamese';
  int threads = 0;
  int sensitivity = 50;
  void setSensitivity(double v) {
    sensitivity = v.round();
    notifyListeners();
  }

  bool keepWarm = true;
  bool loaded = false;
  String _model = '';
  Future<void> _saveTail = Future<void>.value();

  String get model {
    final service = _active;
    final lineup = (service?['models'] as List?)?.cast<String>() ?? const [];
    final choice = service?['selected'] as String?;
    if (choice != null && lineup.contains(choice)) return choice;
    return lineup.contains(_model) ? _model : lineup.firstOrNull ?? '';
  }

  set model(String value) {
    _model = value;
    final service = _active;
    if (service != null) service['selected'] = value;
    notifyListeners();
  }

  Map<String, dynamic>? get _active {
    for (final service in services) {
      if (service['id'] == activeServiceId && service['enabled'] != false)
        return service;
    }
    return services.where((s) => s['enabled'] != false).firstOrNull;
  }

  Map<String, dynamic> get request => {
    'endpoint': _active?['endpoint'] ?? '',
    'key': _active?['key'] ?? '',
    'model': model,
    'target': target,
  };

  List<String> get modelIds =>
      (_active == null
              ? const <String>[]
              : ((_active!['models'] as List?)?.cast<String>() ??
                    const <String>[]))
          .toSet()
          .toList();

  Map<String, String> get customEnv {
    final result = <String, String>{};
    for (final route in ['en', 'latin', 'han', 'korean']) {
      final modelPath = _custom[route]?['model'] as String?;
      final dictPath = _custom[route]?['dictionary'] as String?;
      if (modelPath != null && dictPath != null) {
        final tag = route == 'korean' ? 'KO' : route.toUpperCase();
        result['FUKIDASHI_OCR_CUSTOM_${tag}_MODEL'] = modelPath;
        result['FUKIDASHI_OCR_CUSTOM_${tag}_DICT'] = dictPath;
      }
    }
    return result;
  }

  final Map<String, Map<String, dynamic>> _custom = {};

  Future<void> load() async {
    if (loaded) return;
    try {
      final file = File(p.join(appDir.path, _prefsFile));
      if (await file.exists()) {
        final data =
            jsonDecode(await file.readAsString()) as Map<String, dynamic>;
        target = data['target'] as String? ?? target;
        threads = data['threads'] as int? ?? threads;
        sensitivity = data['sensitivity'] as int? ?? sensitivity;
        keepWarm = data['keepWarm'] as bool? ?? keepWarm;
        activeServiceId = data['activeServiceId'] as String? ?? '';
        _model = data['model'] as String? ?? '';
        for (final value in (data['services'] as List? ?? const [])) {
          final service = Map<String, dynamic>.from(value as Map);
          service['models'] = (service['models'] as List? ?? const [])
              .cast<String>();
          service['enabled'] = service['enabled'] as bool? ?? true;
          service['key'] =
              await _vault.read(key: 'service.${service['id']}') ?? '';
          services.add(service);
        }
        for (final entry in (data['customOcr'] as Map? ?? const {}).entries) {
          _custom[entry.key.toString()] = Map<String, dynamic>.from(
            entry.value as Map,
          );
        }
      }
    } catch (_) {
      // Keep safe defaults; malformed settings should not prevent app startup.
    }
    loaded = true;
    notifyListeners();
  }

  Future<void> save() {
    final next = _saveTail.then((_) => _saveNow(), onError: (_) => _saveNow());
    _saveTail = next;
    return next;
  }

  Future<void> _saveNow() async {
    await appDir.create(recursive: true);
    for (final service in services) {
      final key = service['key'] as String? ?? '';
      if (key.isEmpty) {
        await _vault.delete(key: 'service.${service['id']}');
      } else {
        await _vault.write(key: 'service.${service['id']}', value: key);
      }
    }
    final safeServices = services.map((s) {
      final copy = Map<String, dynamic>.from(s)..remove('key');
      copy['hasKey'] = (s['key'] as String? ?? '').isNotEmpty;
      return copy;
    }).toList();
    final file = File(p.join(appDir.path, _prefsFile));
    final partial = File('${file.path}.tmp');
    await partial.writeAsString(
      jsonEncode({
        'target': target,
        'threads': threads,
        'sensitivity': sensitivity,
        'keepWarm': keepWarm,
        'activeServiceId': activeServiceId,
        'model': model,
        'services': safeServices,
        'customOcr': _custom,
      }),
      flush: true,
    );
    await partial.rename(file.path);
    notifyListeners();
  }

  void putService(Map<String, dynamic> service) {
    final id = service['id'] as String?;
    final index = services.indexWhere((s) => s['id'] == id);
    if (index < 0)
      services.add(service);
    else
      services[index] = service;
    if (activeServiceId.isEmpty) activeServiceId = service['id'] as String;
    final lineup = (service['models'] as List?)?.cast<String>() ?? const [];
    if (_model.isEmpty && lineup.isNotEmpty) _model = lineup.first;
    save();
  }

  Future<void> removeService(String id) async {
    services.removeWhere((s) => s['id'] == id);
    await _vault.delete(key: 'service.$id');
    if (activeServiceId == id) {
      activeServiceId =
          services.where((s) => s['enabled'] != false).firstOrNull?['id']
              as String? ??
          '';
    }
    await save();
  }

  Future<void> setCustom(String route, Map<String, dynamic>? value) async {
    if (value == null) {
      _custom.remove(route);
    } else {
      _custom[route] = value;
    }
    await save();
  }
}

class ServicesScreen extends StatefulWidget {
  const ServicesScreen({super.key});
  @override
  State<ServicesScreen> createState() => _ServicesScreenState();
}

class _ServicesScreenState extends State<ServicesScreen> {
  bool busy = false;
  String status = '';

  Future<void> _fetch(Map<String, dynamic> service) async {
    setState(() {
      busy = true;
      status = 'Fetching models…';
    });
    try {
      final endpoint = _base(service['endpoint'] as String);
      final client = HttpClient()
        ..connectionTimeout = const Duration(seconds: 20);
      final request = await client.getUrl(Uri.parse('$endpoint/models'));
      _authorize(request, service['key'] as String? ?? '');
      final response = await request.close();
      final body = await utf8.decoder.bind(response).join();
      if (response.statusCode < 200 || response.statusCode >= 300)
        throw Exception('HTTP ${response.statusCode}');
      final list =
          (jsonDecode(body)['data'] as List)
              .map((x) => x['id'].toString())
              .where((x) => x.isNotEmpty)
              .toSet()
              .toList()
            ..sort();
      if (list.isEmpty) throw Exception('Endpoint returned no models');
      service['models'] = list;
      service['selected'] = list.contains(service['selected'])
          ? service['selected']
          : list.first;
      await settings.save();
      if (mounted) setState(() => status = '${list.length} models fetched');
    } catch (e) {
      if (mounted) setState(() => status = e.toString());
    } finally {
      if (mounted) setState(() => busy = false);
    }
  }

  void _edit([Map<String, dynamic>? existing]) {
    final formKey = GlobalKey<FormState>();
    final id =
        existing?['id'] as String? ??
        DateTime.now().microsecondsSinceEpoch.toString();
    final name = TextEditingController(
      text: existing?['name'] as String? ?? '',
    );
    final endpoint = TextEditingController(
      text: existing?['endpoint'] as String? ?? 'https://api.example.com/v1',
    );
    final key = TextEditingController(text: existing?['key'] as String? ?? '');
    final models = TextEditingController(
      text: ((existing?['models'] as List?)?.join('\n') ?? ''),
    );
    final alias = TextEditingController(
      text: jsonEncode(existing?['aliases'] ?? <String, String>{}),
    );
    var showKey = false;
    showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, refresh) => Padding(
          padding: EdgeInsets.fromLTRB(
            20,
            20,
            20,
            MediaQuery.viewInsetsOf(ctx).bottom + 20,
          ),
          child: Form(
            key: formKey,
            child: SingleChildScrollView(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Text(
                    existing == null ? 'Add API service' : 'Edit service',
                    style: Theme.of(ctx).textTheme.titleLarge,
                  ),
                  const SizedBox(height: 16),
                  _input(name, 'Name'),
                  _input(
                    endpoint,
                    'API endpoint',
                    validator: (v) {
                      final uri = Uri.tryParse(v ?? '');
                      final loopback =
                          uri?.host == 'localhost' ||
                          uri?.host == '127.0.0.1' ||
                          uri?.host == '::1';
                      return uri?.hasAuthority == true &&
                              (uri!.scheme == 'https' ||
                                  (uri.scheme == 'http' && loopback))
                          ? null
                          : 'Use HTTPS (HTTP is allowed only for localhost)';
                    },
                  ),
                  TextFormField(
                    controller: key,
                    obscureText: !showKey,
                    decoration: InputDecoration(
                      labelText: 'API key',
                      helperText: 'Stored encrypted in the OS secure store',
                      suffixIcon: IconButton(
                        tooltip: showKey ? 'Hide key' : 'Show key',
                        onPressed: () => refresh(() => showKey = !showKey),
                        icon: Icon(
                          showKey ? Icons.visibility_off : Icons.visibility,
                        ),
                      ),
                    ),
                  ),
                  _input(models, 'Models (one per line)'),
                  _input(alias, 'Model aliases (JSON, optional)'),
                  const SizedBox(height: 12),
                  FilledButton(
                    onPressed: busy
                        ? null
                        : () async {
                            if (!(formKey.currentState?.validate() ?? false))
                              return;
                            Map<String, String> aliases;
                            try {
                              aliases = Map<String, String>.from(
                                jsonDecode(
                                  alias.text.isEmpty ? '{}' : alias.text,
                                ),
                              );
                            } catch (_) {
                              ScaffoldMessenger.of(ctx).showSnackBar(
                                const SnackBar(
                                  content: Text(
                                    'Aliases must be a JSON object',
                                  ),
                                ),
                              );
                              return;
                            }
                            final chosen = models.text
                                .split(RegExp(r'[\n,;]'))
                                .map((s) => s.trim())
                                .where((s) => s.isNotEmpty)
                                .toSet()
                                .toList();
                            settings.putService({
                              'id': id,
                              'name': name.text.trim(),
                              'endpoint': endpoint.text.trim(),
                              'key': key.text.trim(),
                              'models': chosen,
                              'selected':
                                  existing?['selected'] ??
                                  chosen.firstOrNull ??
                                  '',
                              'aliases': aliases,
                              'enabled': existing?['enabled'] ?? true,
                            });
                            if (ctx.mounted) Navigator.pop(ctx);
                          },
                    child: const Text('Save service'),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) => AnimatedBuilder(
    animation: settings,
    builder: (context, _) => Scaffold(
      appBar: AppBar(
        title: const Text('API services'),
        actions: [
          IconButton(onPressed: () => _edit(), icon: const Icon(Icons.add)),
        ],
      ),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          for (final service in settings.services)
            Card(
              child: Padding(
                padding: const EdgeInsets.all(14),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        Expanded(
                          child: Text(
                            service['name'] as String? ?? '',
                            style: Theme.of(context).textTheme.titleMedium,
                          ),
                        ),
                        IconButton(
                          onPressed: () => _edit(service),
                          icon: const Icon(Icons.edit),
                        ),
                        IconButton(
                          onPressed: () =>
                              settings.removeService(service['id'] as String),
                          icon: const Icon(Icons.delete_outline),
                        ),
                      ],
                    ),
                    Text(service['endpoint'] as String? ?? ''),
                    Text(
                      (service['hasKey'] == true ||
                              (service['key'] as String? ?? '').isNotEmpty)
                          ? 'API key saved securely'
                          : 'No API key',
                      style: Theme.of(context).textTheme.bodySmall,
                    ),
                    Row(
                      children: [
                        OutlinedButton(
                          onPressed: busy ? null : () => _fetch(service),
                          child: const Text('Fetch models'),
                        ),
                        const SizedBox(width: 8),
                        if (settings.activeServiceId != service['id'] &&
                            service['enabled'] != false)
                          TextButton(
                            onPressed: () async {
                              settings.activeServiceId =
                                  service['id'] as String;
                              await settings.save();
                            },
                            child: const Text('Set active'),
                          ),
                      ],
                    ),
                    SwitchListTile(
                      dense: true,
                      contentPadding: EdgeInsets.zero,
                      title: const Text('Service enabled'),
                      value: service['enabled'] != false,
                      onChanged: (enabled) async {
                        service['enabled'] = enabled;
                        if (!enabled &&
                            settings.activeServiceId == service['id']) {
                          settings.activeServiceId =
                              settings.services
                                      .where(
                                        (s) =>
                                            s['id'] != service['id'] &&
                                            s['enabled'] != false,
                                      )
                                      .firstOrNull?['id']
                                  as String? ??
                              '';
                        } else if (enabled &&
                            settings.activeServiceId.isEmpty) {
                          settings.activeServiceId = service['id'] as String;
                        }
                        await settings.save();
                        if (mounted) setState(() {});
                      },
                    ),
                    if ((service['models'] as List).isNotEmpty)
                      ListTile(
                        contentPadding: EdgeInsets.zero,
                        leading: const Icon(CupertinoIcons.heart),
                        title: const Text('Model health check'),
                        subtitle: Text(
                          '${(service["models"] as List).length} models',
                        ),
                        trailing: const Icon(
                          CupertinoIcons.chevron_right,
                          size: 16,
                        ),
                        onTap: () => Navigator.push(
                          context,
                          MaterialPageRoute(builder: (_) => _Health(service)),
                        ),
                      ),
                  ],
                ),
              ),
            ),
          OutlinedButton.icon(
            onPressed: () => _edit(),
            icon: const Icon(Icons.add),
            label: const Text('Add service'),
          ),
          if (status.isNotEmpty)
            Padding(padding: const EdgeInsets.all(10), child: Text(status)),
        ],
      ),
    ),
  );
}

class ModelsScreen extends StatefulWidget {
  const ModelsScreen({super.key});
  @override
  State<ModelsScreen> createState() => _ModelsScreenState();
}

class _ModelsScreenState extends State<ModelsScreen> {
  List<Map<String, dynamic>> catalog = [];
  String category = 'OCR';
  String status = '';
  String working = '';
  bool installingEssentials = false;
  double progress = 0;
  String query = '';
  final categories = const [
    'OCR',
    'Segment',
    'Detection',
    'Inpainting',
    'Other',
  ];

  @override
  void initState() {
    super.initState();
    _loadCatalog();
  }

  Future<void> _loadCatalog() async {
    try {
      catalog =
          (jsonDecode(await rootBundle.loadString('assets/catalog.json'))
                  as List)
              .cast<Map>()
              .map((e) => Map<String, dynamic>.from(e))
              .toList();
    } catch (e) {
      status = 'Could not read model catalog: $e';
    }
    if (mounted) setState(() {});
  }

  Future<bool> _isInstalled(Map<String, dynamic> pack) async {
    final files = (pack['files'] as List).cast<Map>();
    for (final entry in files) {
      final file = File(p.join(appDir.path, 'models', entry['path'] as String));
      if (!await file.exists() || await file.length() != entry['size'])
        return false;
      final digest = await sha256.bind(file.openRead()).first;
      if (digest.toString() != entry['sha256']) return false;
    }
    return true;
  }

  Future<bool> _manage(
    Map<String, dynamic> pack, {
    required bool install,
  }) async {
    if (working.isNotEmpty) return false;
    final id = pack['id'] as String;
    setState(() {
      working = id;
      progress = 0;
      status = install
          ? 'Downloading ${pack['name']}…'
          : 'Removing ${pack['name']}…';
    });
    try {
      final root = Directory(p.join(appDir.path, 'models'));
      if (install) {
        for (final entry in (pack['files'] as List).cast<Map>()) {
          final relative = entry['path'] as String;
          final destination = File(p.join(root.path, relative));
          await destination.parent.create(recursive: true);
          if (await destination.exists()) {
            final currentHash =
                (await sha256.bind(destination.openRead()).first).toString();
            if (currentHash == entry['sha256']) continue;
            if (entry['previousSha256'] == null ||
                currentHash != entry['previousSha256']) {
              throw Exception(
                'Existing unrecognized model was left untouched: $relative',
              );
            }
          }
          final stage = File('${destination.path}.download');
          final client = HttpClient()
            ..connectionTimeout = const Duration(seconds: 30);
          final req = await client.getUrl(Uri.parse(entry['url'] as String));
          final response = await req.close();
          if (response.statusCode < 200 || response.statusCode >= 300)
            throw Exception('Download $relative: HTTP ${response.statusCode}');
          final sink = stage.openWrite();
          var received = 0;
          try {
            await for (final chunk in response.timeout(
              const Duration(seconds: 45),
            )) {
              received += chunk.length;
              if (received > entry['size'])
                throw Exception('Model exceeds catalog size.');
              sink.add(chunk);
              if (mounted)
                setState(() => progress = received / (entry['size'] as int));
            }
            await sink.flush();
          } finally {
            await sink.close();
            client.close(force: true);
            if (received != entry['size'] && await stage.exists())
              await stage.delete();
          }
          if (received != entry['size'] ||
              (await sha256.bind(stage.openRead()).first).toString() !=
                  entry['sha256']) {
            await stage.delete();
            throw Exception('Size or SHA-256 verification failed: $relative');
          }
          await stage.rename(destination.path);
        }
        if (!await _isInstalled(pack)) {
          throw Exception('Verification failed for ${pack['name']}');
        }
        status = 'Installed and verified ${pack['name']}';
      } else {
        for (final entry in (pack['files'] as List).cast<Map>()) {
          final file = File(p.join(root.path, entry['path'] as String));
          final resolved = p.normalize(file.path);
          if (!p.isWithin(root.path, resolved))
            throw Exception('Refusing path outside model store');
          if (await file.exists()) {
            final currentHash = (await sha256.bind(file.openRead()).first)
                .toString();
            if (currentHash != entry['sha256'] &&
                currentHash != entry['previousSha256']) {
              throw Exception(
                'Unrecognized model was left untouched: ${entry['path']}',
              );
            }
            await file.delete();
          }
        }
        status = 'Removed ${pack['name']}';
      }
    } catch (e) {
      status = 'Model operation failed: $e';
      return false;
    } finally {
      if (mounted)
        setState(() {
          working = '';
          progress = 0;
        });
    }
    return true;
  }

  Future<void> _installEssentials() async {
    if (installingEssentials || working.isNotEmpty || catalog.isEmpty) return;
    final languages = {
      for (final pack in catalog.where(
        (v) => v['category'] == 'OCR' && v['id'] != 'baberu',
      ))
        pack['name'] as String: pack['id'] as String,
    };
    final language = await showDialog<String>(
      context: context,
      builder: (ctx) => SimpleDialog(
        title: const Text('Source language for OCR'),
        children: [
          for (final name in languages.keys)
            SimpleDialogOption(
              onPressed: () => Navigator.pop(ctx, name),
              child: Text(name),
            ),
        ],
      ),
    );
    if (!mounted || language == null) return;
    // The router scores English and Latin together, and compares Japanese
    // crops against the Han recognizer before selecting the final script.
    final ids = <String>{
      languages[language]!,
      'en',
      'latin',
      if (languages[language] == 'ja') 'zh',
      'comic-detector-v4',
      'osd-script-detection',
      'ppocr-v5-text-detection',
      'lama-manga',
    };
    final packs = <Map<String, dynamic>>[];
    for (final id in ids) {
      final pack = catalog.where((v) => v['id'] == id).firstOrNull;
      if (pack == null) {
        setState(
          () => status = 'Required model is missing from the catalog: $id',
        );
        return;
      }
      packs.add(pack);
    }
    final bytes = packs.fold<int>(
      0,
      (sum, pack) =>
          sum +
          (pack['files'] as List).cast<Map>().fold<int>(
            0,
            (n, f) => n + (f['size'] as int),
          ),
    );
    final confirm = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: const Text('Install essentials'),
        content: Text(
          '${packs.map((pack) => pack["name"]).join(", ")}. Combined size ${(bytes / (1024 * 1024)).toStringAsFixed(1)} MB. Installed files will be skipped.',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(ctx, false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(ctx, true),
            child: const Text('Install'),
          ),
        ],
      ),
    );
    if (!mounted || confirm != true) return;
    setState(() => installingEssentials = true);
    try {
      for (final pack in packs) {
        if (!mounted) return;
        if (await _isInstalled(pack)) continue;
        if (!mounted) return;
        if (!await _manage(pack, install: true)) return;
      }
      if (mounted)
        setState(
          () => status = 'Essentials installed and verified for $language',
        );
    } catch (e) {
      if (mounted)
        setState(() => status = 'Essentials installation failed: $e');
    } finally {
      if (mounted) setState(() => installingEssentials = false);
    }
  }

  Future<void> _addCustom() async {
    const routes = {
      'English': 'en',
      'Latin languages': 'latin',
      'Chinese / Japanese': 'han',
      'Korean': 'korean',
    };
    final route = await showDialog<String>(
      context: context,
      builder: (ctx) => SimpleDialog(
        title: const Text('OCR route'),
        children: [
          for (final r in routes.keys)
            SimpleDialogOption(
              onPressed: () => Navigator.pop(ctx, r),
              child: Text(r),
            ),
        ],
      ),
    );
    if (route == null) return;
    final modelPick = await FilePicker.platform.pickFiles(
      type: FileType.custom,
      allowedExtensions: ['onnx'],
      withData: false,
    );
    if (modelPick == null || modelPick.files.single.path == null) return;
    final dictPick = await FilePicker.platform.pickFiles(
      type: FileType.custom,
      allowedExtensions: ['txt'],
      withData: true,
    );
    if (dictPick == null || dictPick.files.single.path == null) return;
    final sourceModel = File(modelPick.files.single.path!);
    final dictBytes =
        dictPick.files.single.bytes ??
        await File(dictPick.files.single.path!).readAsBytes();
    if (await sourceModel.length() < 16 ||
        await sourceModel.length() > 1024 * 1024 * 1024 ||
        dictBytes.isEmpty ||
        dictBytes.length > 32 * 1024 * 1024 ||
        dictBytes.contains(0) ||
        utf8.decode(dictBytes, allowMalformed: true).contains('\uFFFD')) {
      setState(
        () => status = 'Choose a non-empty ONNX file and UTF-8 CTC dictionary',
      );
      return;
    }
    final id = routes[route]!;
    final folder = Directory(
      p.join(
        appDir.path,
        'models',
        'custom_ocr',
        id,
        DateTime.now().microsecondsSinceEpoch.toString(),
      ),
    );
    try {
      await folder.create(recursive: true);
      await sourceModel.copy(p.join(folder.path, 'model.onnx'));
      await File(p.join(folder.path, 'dictionary.txt')).writeAsBytes(dictBytes);
      await File(p.join(folder.path, 'model.json')).writeAsString(
        jsonEncode({
          'format': 'ppocr-ctc',
          'route': id,
          'name': p.basenameWithoutExtension(sourceModel.path),
        }),
      );
      final result = await core({'op': 'check_ctc', 'folder': folder.path});
      if (result['ok'] != true)
        throw Exception(result['error'] ?? 'ONNX CTC validation failed');
      await settings.setCustom(id, {
        'model': p.join(folder.path, 'model.onnx'),
        'dictionary': p.join(folder.path, 'dictionary.txt'),
        'name': p.basenameWithoutExtension(sourceModel.path),
      });
      setState(
        () => status = 'Custom OCR model validated and activated for $route',
      );
    } catch (e) {
      if (await folder.exists()) await folder.delete(recursive: true);
      setState(() => status = 'Custom model was not activated: $e');
    }
  }

  Future<void> _removeCustom(String route) async {
    final item = settings._custom[route];
    if (item == null) return;
    final model = File(item['model'] as String);
    final folder = model.parent;
    final base = p.normalize(
      p.join(appDir.path, 'models', 'custom_ocr', route),
    );
    if (!p.isWithin(base, folder.path)) {
      setState(
        () => status = 'Refusing to delete model outside managed directory',
      );
      return;
    }
    await folder.delete(recursive: true);
    await settings.setCustom(route, null);
    setState(() => status = 'Custom model removed; built-in route restored');
  }

  @override
  Widget build(BuildContext context) => AnimatedBuilder(
    animation: settings,
    builder: (context, _) => Scaffold(
      appBar: AppBar(
        title: const Text('Models'),
        actions: [
          if (category == 'OCR')
            IconButton(
              tooltip: 'Add custom OCR model',
              onPressed: working.isEmpty && !installingEssentials
                  ? _addCustom
                  : null,
              icon: const Icon(Icons.add),
            ),
        ],
      ),
      body: ListView(
        padding: const EdgeInsets.only(bottom: 16),
        children: [
          SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            padding: const EdgeInsets.symmetric(horizontal: 12),
            child: Row(
              children: [
                for (final c in categories)
                  Padding(
                    padding: const EdgeInsets.only(right: 6),
                    child: ChoiceChip(
                      label: Text(c),
                      selected: category == c,
                      onSelected: (_) => setState(() => category = c),
                    ),
                  ),
              ],
            ),
          ),
          Padding(
            padding: const EdgeInsets.all(12),
            child: TextField(
              decoration: const InputDecoration(
                prefixIcon: Icon(Icons.search),
                hintText: 'Search models',
              ),
              onChanged: (v) => setState(() => query = v),
            ),
          ),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 12),
            child: FilledButton.icon(
              onPressed:
                  catalog.isEmpty || working.isNotEmpty || installingEssentials
                  ? null
                  : _installEssentials,
              icon: const Icon(Icons.download_for_offline_outlined),
              label: Text(
                installingEssentials
                    ? 'Installing essentials…'
                    : 'Install essentials',
              ),
            ),
          ),
          if (status.isNotEmpty)
            Padding(padding: const EdgeInsets.all(10), child: Text(status)),
          if (category == 'OCR')
            for (final entry in settings._custom.entries)
              if (entry.value.isNotEmpty)
                Card(
                  child: ListTile(
                    title: Text('Custom OCR · ${entry.key}'),
                    subtitle: Text(
                      entry.value['name'] as String? ?? 'Verified CTC model',
                    ),
                    trailing: IconButton(
                      icon: const Icon(Icons.delete_outline),
                      onPressed: working.isEmpty && !installingEssentials
                          ? () => _removeCustom(entry.key)
                          : null,
                    ),
                  ),
                ),
          for (final pack in catalog.where(
            (m) =>
                m['category'] == category &&
                ('${m['name']} ${m['description']}'.toLowerCase().contains(
                  query.toLowerCase(),
                )),
          ))
            _PackTile(
              key: ValueKey(pack['id']),
              pack: pack,
              busy: working == pack['id'],
              disabled: working.isNotEmpty || installingEssentials,
              progress: progress,
              onInstall: () => _manage(pack, install: true),
              onDelete: () => _manage(pack, install: false),
            ),
        ],
      ),
    ),
  );
}

class _PackTile extends StatefulWidget {
  const _PackTile({
    super.key,
    required this.pack,
    required this.busy,
    required this.disabled,
    required this.progress,
    required this.onInstall,
    required this.onDelete,
  });
  final Map<String, dynamic> pack;
  final bool busy;
  final bool disabled;
  final double progress;
  final VoidCallback onInstall;
  final VoidCallback onDelete;
  @override
  State<_PackTile> createState() => _PackTileState();
}

class _PackTileState extends State<_PackTile> {
  bool installed = false;
  @override
  void initState() {
    super.initState();
    _check();
  }

  @override
  void didUpdateWidget(covariant _PackTile oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.busy && !widget.busy) _check();
  }

  Future<void> _check() async {
    var ok = true;
    for (final entry in (widget.pack['files'] as List).cast<Map>()) {
      final file = File(p.join(appDir.path, 'models', entry['path'] as String));
      if (!await file.exists() || await file.length() != entry['size']) {
        ok = false;
        break;
      }
      try {
        if ((await sha256.bind(file.openRead()).first).toString() !=
            entry['sha256']) {
          ok = false;
          break;
        }
      } catch (_) {
        ok = false;
        break;
      }
    }
    if (mounted) setState(() => installed = ok);
  }

  @override
  Widget build(BuildContext context) => Card(
    child: Padding(
      padding: const EdgeInsets.all(12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            widget.pack['name'] as String,
            style: Theme.of(context).textTheme.titleMedium,
          ),
          Text(widget.pack['description'] as String? ?? ''),
          if (widget.busy)
            LinearProgressIndicator(value: widget.progress.clamp(0, 1)),
          Row(
            children: [
              Expanded(
                child: Text(
                  widget.busy
                      ? 'Working…'
                      : installed
                      ? 'Installed · SHA-256 verified'
                      : 'Not installed',
                ),
              ),
              if (!installed)
                TextButton(
                  onPressed: widget.disabled ? null : widget.onInstall,
                  child: const Text('Download / Repair'),
                ),
              if (installed)
                IconButton(
                  tooltip: 'Delete',
                  onPressed: widget.disabled ? null : widget.onDelete,
                  icon: const Icon(Icons.delete_outline),
                ),
            ],
          ),
        ],
      ),
    ),
  );
}

class LanguageScreen extends StatelessWidget {
  const LanguageScreen({super.key});
  static const languages = [
    'Vietnamese',
    'English',
    'Japanese',
    'Chinese',
    'Korean',
    'Spanish',
    'Portuguese',
    'French',
    'Italian',
    'German',
  ];
  @override
  Widget build(BuildContext context) => AnimatedBuilder(
    animation: settings,
    builder: (context, _) => Scaffold(
      appBar: AppBar(title: const Text('Language & performance')),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          DropdownButtonFormField<String>(
            initialValue: languages.contains(settings.target)
                ? settings.target
                : 'Vietnamese',
            decoration: const InputDecoration(
              labelText: 'Translation language',
            ),
            items: [
              for (final lang in languages)
                DropdownMenuItem(value: lang, child: Text(lang)),
            ],
            onChanged: (v) async {
              if (v != null) {
                settings.target = v;
                await settings.save();
              }
            },
          ),
          const SizedBox(height: 20),
          DropdownButtonFormField<int>(
            initialValue: settings.threads,
            decoration: const InputDecoration(
              labelText: 'CPU threads (0 = automatic)',
            ),
            items: [
              for (final n in {0, 1, 2, 4, 6, 8, settings.threads})
                DropdownMenuItem(value: n, child: Text(n == 0 ? 'Auto' : '$n')),
            ],
            onChanged: (v) async {
              settings.threads = v ?? 0;
              await settings.save();
            },
          ),
          SwitchListTile(
            title: const Text('Keep OCR models loaded'),
            subtitle: const Text(
              'Reduces latency between pages; uses more memory',
            ),
            value: settings.keepWarm,
            onChanged: (v) async {
              settings.keepWarm = v;
              await settings.save();
            },
          ),
          ListTile(
            title: const Text('Text detection sensitivity'),
            subtitle: Slider(
              value: settings.sensitivity.toDouble(),
              min: 0,
              max: 100,
              divisions: 100,
              label: '${settings.sensitivity}%',
              onChanged: settings.setSensitivity,
              onChangeEnd: (_) => settings.save(),
            ),
          ),
        ],
      ),
    ),
  );
}

class UpdatesScreen extends StatefulWidget {
  const UpdatesScreen({super.key});
  @override
  State<UpdatesScreen> createState() => _UpdatesScreenState();
}

class _UpdatesScreenState extends State<UpdatesScreen> {
  String status = 'Check published Fukidashi releases';
  bool checking = false;
  Future<void> _check() async {
    setState(() {
      checking = true;
      status = 'Checking for updates…';
    });
    try {
      final client = HttpClient()
        ..connectionTimeout = const Duration(seconds: 15);
      final req = await client.getUrl(Uri.parse(_releaseUrl));
      req.headers.set(HttpHeaders.userAgentHeader, 'Fukidashi-Mobile');
      final response = await req.close();
      final data =
          jsonDecode(await utf8.decoder.bind(response).join())
              as Map<String, dynamic>;
      if (response.statusCode != 200)
        throw Exception('HTTP ${response.statusCode}');
      status = 'Latest release: ${data['tag_name'] ?? 'unknown'}';
    } catch (e) {
      status = 'Update check failed: $e';
    }
    if (mounted) setState(() => checking = false);
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: const Text('Updates')),
    body: Center(
      child: Padding(
        padding: const EdgeInsets.all(24),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            _logo(64),
            const SizedBox(height: 12),
            const Text('Fukidashi'),
            const SizedBox(height: 8),
            Text(status, textAlign: TextAlign.center),
            const SizedBox(height: 18),
            FilledButton(
              onPressed: checking ? null : _check,
              child: Text(checking ? 'Checking…' : 'Check for updates'),
            ),
          ],
        ),
      ),
    ),
  );
}

String _base(String endpoint) {
  final uri = Uri.tryParse(endpoint.trim());
  final loopback =
      uri?.host == 'localhost' ||
      uri?.host == '127.0.0.1' ||
      uri?.host == '::1';
  if (uri == null ||
      uri.userInfo.isNotEmpty ||
      uri.hasQuery ||
      uri.hasFragment ||
      !uri.hasAuthority ||
      !(uri.scheme == 'https' || (uri.scheme == 'http' && loopback))) {
    throw const FormatException(
      'Use HTTPS (HTTP is allowed only for localhost)',
    );
  }
  return endpoint.trim().replaceFirst(RegExp(r'/+$'), '');
}

void _authorize(HttpClientRequest request, String key) {
  if (key.isNotEmpty)
    request.headers.set(
      HttpHeaders.authorizationHeader,
      'Bearer ${key.trim()}',
    );
}

Widget _input(
  TextEditingController controller,
  String label, {
  String? Function(String?)? validator,
}) => Padding(
  padding: const EdgeInsets.only(bottom: 10),
  child: TextFormField(
    controller: controller,
    validator: validator,
    decoration: InputDecoration(labelText: label),
  ),
);

class _Health extends StatefulWidget {
  final Map<String, dynamic> service;
  const _Health(this.service);
  @override
  State<_Health> createState() => _HealthState();
}

class _HealthState extends State<_Health> {
  final results = <String, String>{};
  String filter = '';
  String? running;
  HttpClient? client;
  @override
  void dispose() {
    client?.close(force: true);
    super.dispose();
  }

  Future<void> check(List<String> ids) async {
    if (running != null) return;
    for (final id in ids) {
      if (!mounted) return;
      setState(() => running = id);
      final clock = Stopwatch()..start();
      final conn = HttpClient()
        ..connectionTimeout = const Duration(seconds: 15);
      client = conn;
      try {
        final url = _base(widget.service['endpoint']);
        final req = await conn.postUrl(Uri.parse('$url/chat/completions'));
        req.followRedirects = false;
        req.headers.contentType = ContentType.json;
        _authorize(req, widget.service['key'] ?? '');
        req.write(
          jsonEncode({
            'model': id,
            'messages': [
              {'role': 'user', 'content': 'hi'},
            ],
            'stream': false,
            'max_tokens': 1,
          }),
        );
        final response = await req.close().timeout(const Duration(seconds: 40));
        if (response.statusCode < 200 || response.statusCode >= 300)
          throw HttpException('HTTP ${response.statusCode}');
        final data = jsonDecode(
          await response
              .timeout(const Duration(seconds: 20))
              .transform(utf8.decoder)
              .join(),
        );
        if (data is! Map || data['choices'] is! List || data['choices'].isEmpty)
          throw const FormatException();
        results[id] = 'Healthy · ${clock.elapsedMilliseconds} ms';
      } catch (e) {
        results[id] = e is HttpException ? e.message : 'No valid response';
      } finally {
        conn.close(force: true);
        client = null;
      }
    }
    if (mounted) setState(() => running = null);
  }

  @override
  Widget build(BuildContext context) {
    final ids = (widget.service['models'] as List)
        .cast<String>()
        .where((s) => s.toLowerCase().contains(filter.toLowerCase()))
        .toList();
    return Scaffold(
      appBar: AppBar(title: const Text('Health Check')),
      body: SafeArea(
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text(
                '${widget.service["name"]}  ·  ${results.values.where((v) => v.startsWith("Healthy")).length} healthy',
                style: _sub,
              ),
              _gap,
              TextField(
                onChanged: (v) => setState(() => filter = v),
                decoration: const InputDecoration(
                  prefixIcon: Icon(Icons.search),
                  hintText: 'Search model IDs',
                ),
              ),
              _gap,
              const Text(
                'Sends “hi” once per checked model. Your service may charge for each request.',
                style: _sub,
              ),
              _gap,
              Expanded(
                child: ListView.builder(
                  itemCount: ids.length,
                  itemBuilder: (_, i) {
                    final id = ids[i], value = results[id];
                    return Card(
                      child: ListTile(
                        title: Text(id),
                        subtitle: Text(
                          running == id ? 'Checking…' : value ?? 'Not checked',
                          style: TextStyle(
                            color: value == null
                                ? _muted
                                : value.startsWith('Healthy')
                                ? Colors.greenAccent
                                : Colors.redAccent,
                          ),
                        ),
                        trailing: TextButton(
                          onPressed: running == null ? () => check([id]) : null,
                          child: const Text('Check'),
                        ),
                      ),
                    );
                  },
                ),
              ),
              _gap,
              FilledButton(
                onPressed: running != null || ids.isEmpty
                    ? null
                    : () => check(ids),
                child: Text(
                  filter.isEmpty
                      ? 'Check All Models'
                      : 'Check ${ids.length} matching models',
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
