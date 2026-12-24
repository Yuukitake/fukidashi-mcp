part of 'main.dart';

/// Native Flutter QA editor for a translated chapter. The project file remains
/// the source of truth; each page render is atomically committed by the Rust
/// bridge so edits survive process and device restarts.
class QaEditor extends StatefulWidget {
  const QaEditor({super.key, required this.job});
  final String job;

  @override
  State<QaEditor> createState() => _QaEditorState();
}

class _QaEditorState extends State<QaEditor> {
  Map<String, dynamic> _project = {};
  int _pageIndex = 0;
  int _selected = -1;
  String _variant = 'Rendered';
  bool _busy = false;
  bool _dirty = false;
  bool _revertCleaned = true;
  bool _drawRegion = false;
  bool _manual = false;
  bool _drawNote = false;
  String _paintMode = '';
  double _brushSize = 24;
  List<Offset> _strokePreview = [];
  bool _saving = false;
  int _revision = 0;
  Size _sourceSize = Size.zero;
  Rect? _draftRect;
  Offset? _drawStart;
  Timer? _saveTimer;
  final TransformationController _zoom = TransformationController();
  final TextEditingController _translation = TextEditingController();
  final TextEditingController _note = TextEditingController();
  final FocusNode _textFocus = FocusNode();
  String _status = 'Ready';
  String _ink = 'black';
  double _fontSize = 24;
  StateSetter? _inspectorRefresh;

  List<dynamic> get _pages => (_project['pages'] as List?) ?? const [];
  Map<String, dynamic> get _page => _pageIndex < _pages.length
      ? Map<String, dynamic>.from(_pages[_pageIndex] as Map)
      : <String, dynamic>{};
  List<Map<String, dynamic>> get _bubbles =>
      ((_page['bubbles'] as List?) ?? const [])
          .map((e) => Map<String, dynamic>.from(e as Map))
          .toList();
  List<Map<String, dynamic>> get _annotations =>
      ((_page['qa_annotations'] as List?) ?? const [])
          .map((e) => Map<String, dynamic>.from(e as Map))
          .toList();
  List<Map<String, dynamic>> get _removed =>
      ((_page['removed_bubbles'] as List?) ?? const [])
          .map((e) => Map<String, dynamic>.from(e as Map))
          .toList();
  List<Map<String, dynamic>> get _strokes =>
      ((_page['correction_strokes'] as List?) ?? const [])
          .map((e) => Map<String, dynamic>.from(e as Map))
          .toList();
  Map<String, dynamic>? get _selectedBubble =>
      _selected >= 0 && _selected < _bubbles.length
      ? _bubbles[_selected]
      : null;

  @override
  void initState() {
    super.initState();
    _loadProject();
  }

  @override
  void dispose() {
    _saveTimer?.cancel();
    _zoom.dispose();
    _translation.dispose();
    _note.dispose();
    _textFocus.dispose();
    super.dispose();
  }

  Future<void> _loadProject() async {
    try {
      final selectedId = _selectedBubble?['id'];
      final decoded = jsonDecode(
        await File(p.join(widget.job, 'project.json')).readAsString(),
      );
      if (!mounted) return;
      setState(() {
        _project = Map<String, dynamic>.from(decoded as Map);
        _pageIndex = _pageIndex
            .clamp(0, math.max(0, _pages.length - 1))
            .toInt();
      });
      final restoredIndex = selectedId == null
          ? -1
          : _bubbles.indexWhere((b) => b['id'] == selectedId);
      _select(restoredIndex);
      _resolveImageSize();
    } catch (e) {
      if (mounted) setState(() => _status = 'Could not open project: $e');
    }
  }

  String _imagePath() {
    final raw = switch (_variant) {
      'Source' => _page['image_path'],
      'Cleaned' =>
        _page['corrected_cleaned_image_path'] ??
            _page['cleaned_image_path'] ??
            _page['image_path'],
      _ =>
        _page['rendered_image_path'] ??
            _page['corrected_cleaned_image_path'] ??
            _page['cleaned_image_path'] ??
            _page['image_path'],
    };
    if (raw == null) return '';
    final value = raw.toString();
    return p.isAbsolute(value) ? value : p.join(widget.job, value);
  }

  Future<void> _resolveImageSize() async {
    final path = _imagePath();
    if (path.isEmpty) return;
    try {
      final bytes = await File(path).readAsBytes();
      final codec = await instantiateImageCodec(bytes);
      final frame = await codec.getNextFrame();
      codec.dispose();
      final dimensions = Size(
        frame.image.width.toDouble(),
        frame.image.height.toDouble(),
      );
      frame.image.dispose();
      if (mounted && path == _imagePath())
        setState(() => _sourceSize = dimensions);
    } catch (_) {
      if (mounted) setState(() => _sourceSize = Size.zero);
    }
  }

  void _select(int index) {
    final bubbles = _bubbles;
    setState(() {
      _selected = index >= 0 && index < bubbles.length ? index : -1;
      final b = _selected >= 0 ? bubbles[_selected] : <String, dynamic>{};
      _translation.text = (b['translation'] ?? b['text'] ?? '').toString();
      _note.text = (b['note'] ?? '').toString();
      _ink = (b['text_color'] ?? 'black').toString();
      _fontSize = (b['font_size'] as num?)?.toDouble() ?? 24;
      _revertCleaned = true;
    });
  }

  void _scheduleSave() {
    _saveTimer?.cancel();
    setState(() {
      _revision++;
      _dirty = true;
      _variant = 'Rendered';
      _status = 'Unsaved changes';
    });
    _saveTimer = Timer(const Duration(milliseconds: 600), _savePage);
  }

  Future<bool> _savePage() async {
    if (_saving || !_dirty || _pageIndex >= _pages.length) return !_dirty;
    final invalid = _bubbles.indexWhere(
      (b) =>
          b['preserve_source'] != true &&
          b['keep_source'] != true &&
          b['preserve_by_default'] != true &&
          (b['translation'] ?? b['text'] ?? '').toString().trim().isEmpty,
    );
    if (invalid >= 0) {
      setState(() => _status = 'Enter a translation or delete the empty box.');
      return false;
    }
    _saving = true;
    final submitRevision = _revision;
    final submitPageIndex = _pageIndex;
    _saveTimer?.cancel();
    setState(() => _status = 'Saving page…');
    try {
      final current = Map<String, dynamic>.from(_pages[submitPageIndex] as Map);
      final result = await core({
        'op': 'render',
        'job': widget.job,
        'index': submitPageIndex,
        'bubbles': jsonDecode(jsonEncode(current['bubbles'] ?? [])),
        'strokes': jsonDecode(jsonEncode(current['correction_strokes'] ?? [])),
        'annotations': jsonDecode(jsonEncode(current['qa_annotations'] ?? [])),
        'removed_bubbles': jsonDecode(
          jsonEncode(current['removed_bubbles'] ?? []),
        ),
      });
      if (result['ok'] == false)
        throw StateError('${result['error'] ?? 'Render failed'}');
      if (_revision == submitRevision) {
        final path = _imagePath();
        if (path.isNotEmpty) await FileImage(File(path)).evict();
        if (!mounted || _revision != submitRevision) return false;
        await _loadProject();
        if (mounted)
          setState(() {
            _dirty = false;
            _status = 'Page saved';
          });
      } else if (mounted) {
        setState(() => _status = 'Saving latest edits…');
      }
    } catch (e) {
      if (mounted) setState(() => _status = 'Save failed: $e');
      return false;
    } finally {
      _saving = false;
      if (mounted && _dirty && _revision != submitRevision) {
        _saveTimer?.cancel();
        _saveTimer = Timer(const Duration(milliseconds: 150), _savePage);
      }
    }
    return !_dirty;
  }

  void _updateBubble(void Function(Map<String, dynamic>) update) {
    if (_selected < 0 || _selected >= _bubbles.length) return;
    final page = Map<String, dynamic>.from(_pages[_pageIndex] as Map);
    final bubbles = _bubbles;
    update(bubbles[_selected]);
    page['bubbles'] = bubbles;
    _pages[_pageIndex] = page;
    _scheduleSave();
  }

  Future<void> _changePage(int index) async {
    if (_busy || index < 0 || index >= _pages.length || index == _pageIndex)
      return;
    _saveTimer?.cancel();
    _discardEmptyManualDraft();
    if (_dirty && !await _savePage()) return;
    if (!mounted) return;
    setState(() {
      _pageIndex = index;
      _selected = -1;
      _sourceSize = Size.zero;
      _zoom.value = Matrix4.identity();
    });
    _select(-1);
    _resolveImageSize();
  }

  Map<String, dynamic> _bbox(Map<String, dynamic> bubble) =>
      Map<String, dynamic>.from(
        bubble['bbox'] ?? bubble['text_bbox'] ?? const {},
      );

  String _pathForPage(Map<String, dynamic> page) {
    final raw = page['image_path'];
    if (raw == null) return '';
    final value = raw.toString();
    return p.isAbsolute(value) ? value : p.join(widget.job, value);
  }

  bool _discardEmptyManualDraft() {
    final bubbles = _bubbles;
    final filtered = bubbles.where((bubble) {
      final empty = (bubble['translation'] ?? bubble['text'] ?? '')
          .toString()
          .trim()
          .isEmpty;
      return !((bubble['manual'] == true ||
              (bubble['id'] ?? '').toString().startsWith('manual-')) &&
          empty);
    }).toList();
    if (filtered.length == bubbles.length) return false;
    final page = Map<String, dynamic>.from(_pages[_pageIndex] as Map);
    page['bubbles'] = filtered;
    _pages[_pageIndex] = page;
    _selected = -1;
    _translation.clear();
    setState(() {
      _revision++;
      _dirty = true;
      _status = 'Empty text box discarded';
    });
    return true;
  }

  void _moveBubbleBy(Offset delta, Size canvas, {bool resize = false}) {
    final bubble = _selectedBubble;
    if (bubble == null || canvas.isEmpty || _busy) return;
    final page = Map<String, dynamic>.from(_pages[_pageIndex] as Map);
    final bubbles = _bubbles;
    final current = bubbles[_selected];
    final box = _bbox(current);
    if (box.isEmpty) return;
    final dx = delta.dx * _sourceSize.width / canvas.width;
    final dy = delta.dy * _sourceSize.height / canvas.height;
    current['original_clean_bbox'] ??= Map<String, dynamic>.from(
      current['source_repair_bbox'] ?? current['text_bbox'] ?? box,
    );
    final x1 = (box['x1'] as num).toDouble();
    final y1 = (box['y1'] as num).toDouble();
    final x2 = (box['x2'] as num).toDouble();
    final y2 = (box['y2'] as num).toDouble();
    if (resize) {
      box['x2'] = (x2 + dx).clamp(
        math.min(x1 + 12, _sourceSize.width),
        _sourceSize.width,
      );
      box['y2'] = (y2 + dy).clamp(
        math.min(y1 + 12, _sourceSize.height),
        _sourceSize.height,
      );
    } else {
      final width = x2 - x1;
      final height = y2 - y1;
      final nx = (x1 + dx).clamp(0, math.max(0, _sourceSize.width - width));
      final ny = (y1 + dy).clamp(0, math.max(0, _sourceSize.height - height));
      box['x1'] = nx;
      box['y1'] = ny;
      box['x2'] = nx + width;
      box['y2'] = ny + height;
    }
    current['bbox'] = box;
    current['render_dirty'] = true;
    page['bubbles'] = bubbles;
    _pages[_pageIndex] = page;
    setState(() {
      _revision++;
      _dirty = true;
      _variant = 'Rendered';
    });
  }

  void _finishStroke(Size canvas) {
    if (_strokePreview.isEmpty || _sourceSize.isEmpty || canvas.isEmpty) return;
    final page = Map<String, dynamic>.from(_pages[_pageIndex] as Map);
    final strokes = _strokes;
    strokes.add({
      'mode': _paintMode == 'eraser' ? 'restore' : 'cover',
      'color': '#ffffff',
      'size': _brushSize * _sourceSize.width / canvas.width,
      'points': _strokePreview
          .map(
            (point) => {
              'x': point.dx * _sourceSize.width / canvas.width,
              'y': point.dy * _sourceSize.height / canvas.height,
            },
          )
          .toList(),
    });
    final points = strokes.last['points'] as List;
    if (points.length == 1) points.add(points.first);
    page['correction_strokes'] = strokes;
    _pages[_pageIndex] = page;
    setState(() => _strokePreview = []);
    _scheduleSave();
  }

  Rect _rectFor(Map<String, dynamic> bubble, Size imageSize) {
    final b = _bbox(bubble);
    final x1 = (b['x1'] as num?)?.toDouble() ?? 0;
    final y1 = (b['y1'] as num?)?.toDouble() ?? 0;
    final x2 = (b['x2'] as num?)?.toDouble() ?? x1;
    final y2 = (b['y2'] as num?)?.toDouble() ?? y1;
    return Rect.fromLTRB(
      x1 / imageSize.width,
      y1 / imageSize.height,
      x2 / imageSize.width,
      y2 / imageSize.height,
    );
  }

  Future<void> _recognizeSelection({required bool translate}) async {
    final bubble = _selectedBubble;
    if (bubble == null || _sourceSize.isEmpty || _busy) return;
    final r = _bbox(bubble);
    final requestedId = bubble['id'];
    setState(() {
      _busy = true;
      _status = translate
          ? 'OCR and translating selection…'
          : 'Recognizing selection…';
    });
    _inspectorRefresh?.call(() {});
    try {
      final response = await core({
        ...settings.request,
        'op': 'region',
        'job': widget.job,
        'index': _pageIndex,
        'bbox': r,
        'translate': translate,
      });
      if (!mounted || _selectedBubble?['id'] != requestedId) return;
      _updateBubble((b) {
        b['source_text'] = response['source'] ?? '';
        b['source_ocr'] = response['raw'] ?? response['source'] ?? '';
        if (response['confidence'] != null)
          b['confidence'] = response['confidence'];
        if (response['translation'] != null) {
          b['translation'] = response['translation'];
          b['text'] = response['translation'];
          _translation.text = response['translation'].toString();
        }
        b['needs_review'] = response['review'] == true;
        b['flagged'] = response['review'] == true;
        b['render_dirty'] = true;
      });
      setState(() => _status = 'Selection recognized');
    } catch (e) {
      if (mounted) setState(() => _status = 'OCR failed: $e');
    } finally {
      if (mounted) setState(() => _busy = false);
      _inspectorRefresh?.call(() {});
    }
  }

  void _deleteSelected() {
    final bubble = _selectedBubble;
    if (bubble == null || _busy) return;
    final page = Map<String, dynamic>.from(_pages[_pageIndex] as Map);
    final bubbles = _bubbles;
    final snapshot = Map<String, dynamic>.from(bubble);
    final sourceBox = Map<String, dynamic>.from(
      bubble['original_clean_bbox'] ??
          bubble['source_repair_bbox'] ??
          bubble['text_bbox'] ??
          bubble['bbox'] ??
          {},
    );
    final removed = _removed;
    if ((bubble['text'] ?? '').toString().trim().isNotEmpty)
      removed.add({
        'id': bubble['id'],
        'bbox': sourceBox,
        'restore_source': _revertCleaned,
        'removed_reason': 'operator_deleted',
        'snapshot': snapshot,
        'original_index': _selected,
      });
    bubbles.removeAt(_selected);
    page['bubbles'] = bubbles;
    page['removed_bubbles'] = removed;
    _pages[_pageIndex] = page;
    _select(-1);
    _scheduleSave();
  }

  void _undoDelete() {
    final page = Map<String, dynamic>.from(_pages[_pageIndex] as Map);
    final removed = _removed;
    if (removed.isEmpty || removed.last['snapshot'] is! Map) return;
    final entry = removed.removeLast();
    final bubbles = _bubbles;
    final at = ((entry['original_index'] as num?)?.toInt() ?? bubbles.length)
        .clamp(0, bubbles.length);
    bubbles.insert(at, Map<String, dynamic>.from(entry['snapshot'] as Map));
    page['bubbles'] = bubbles;
    page['removed_bubbles'] = removed;
    _pages[_pageIndex] = page;
    _scheduleSave();
    _select(at);
  }

  void _addRegion(Rect normalized) {
    if (_sourceSize.isEmpty || _busy || _saving) return;
    final page = Map<String, dynamic>.from(_pages[_pageIndex] as Map);
    final bubbles = _bubbles;
    final id = 'manual-${DateTime.now().microsecondsSinceEpoch}';
    bubbles.add({
      'id': id,
      'manual': !_manual,
      'source_text': '',
      'source_ocr': '',
      'text': '',
      'translation': '',
      'kind': 'dialogue',
      'bbox': {
        'x1': normalized.left * _sourceSize.width,
        'y1': normalized.top * _sourceSize.height,
        'x2': normalized.right * _sourceSize.width,
        'y2': normalized.bottom * _sourceSize.height,
      },
      'confidence': 1,
      'reading_order': bubbles.length,
      'needs_review': true,
      'render_dirty': true,
    });
    page['bubbles'] = bubbles;
    _pages[_pageIndex] = page;
    setState(() => _drawRegion = false);
    _select(bubbles.length - 1);
    setState(() {
      _dirty = true;
      _revision++;
    });
    if (_manual) {
      _manual = false;
      _openInspector();
    } else {
      _recognizeSelection(translate: settings.hasEndpoint);
    }
  }

  void _addAnnotation(Rect normalized) {
    final page = Map<String, dynamic>.from(_pages[_pageIndex] as Map);
    final annotations = _annotations;
    annotations.add({
      'x': normalized.left,
      'y': normalized.top,
      'width': normalized.width,
      'height': normalized.height,
      'issue_type': 'General',
      'note': '',
      'clean': false,
      'restore_source': false,
    });
    page['qa_annotations'] = annotations;
    _pages[_pageIndex] = page;
    setState(() => _drawNote = false);
    _scheduleSave();
    _editAnnotation(annotations.length - 1);
  }

  Future<void> _editAnnotation(int index) async {
    if (index < 0 || index >= _annotations.length) return;
    final controller = TextEditingController(
      text: '${_annotations[index]['note'] ?? ''}',
    );
    await showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      useSafeArea: true,
      backgroundColor: const Color(0xff1b1e24),
      builder: (context) => StatefulBuilder(
        builder: (context, modalSetState) {
          final current = _annotations[index];
          void update(String key, dynamic value) {
            final page = Map<String, dynamic>.from(_pages[_pageIndex] as Map);
            final notes = _annotations;
            notes[index][key] = value;
            page['qa_annotations'] = notes;
            _pages[_pageIndex] = page;
            _scheduleSave();
            modalSetState(() {});
          }

          return Padding(
            padding: EdgeInsets.fromLTRB(
              18,
              14,
              18,
              18 + MediaQuery.viewInsetsOf(context).bottom,
            ),
            child: SingleChildScrollView(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      const Expanded(
                        child: Text(
                          'Region note',
                          style: TextStyle(
                            fontSize: 18,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ),
                      TextButton(
                        onPressed: () => Navigator.pop(context),
                        child: const Text('Done'),
                      ),
                    ],
                  ),
                  DropdownButtonFormField<String>(
                    initialValue: '${current['issue_type'] ?? 'General'}',
                    dropdownColor: const Color(0xff292e37),
                    items:
                        const [
                              'General',
                              'Speaker or tone',
                              'OCR mistake',
                              'Keep untranslated',
                              'Cleaning artifact',
                              'Sound effect',
                              'Layout issue',
                            ]
                            .map(
                              (v) => DropdownMenuItem(value: v, child: Text(v)),
                            )
                            .toList(),
                    onChanged: (v) {
                      if (v != null) update('issue_type', v);
                    },
                  ),
                  const SizedBox(height: 10),
                  TextField(
                    controller: controller,
                    minLines: 2,
                    maxLines: 5,
                    decoration: const InputDecoration(
                      hintText: 'Describe the issue in this region',
                      filled: true,
                    ),
                    onChanged: (v) => update('note', v),
                  ),
                  SwitchListTile(
                    contentPadding: EdgeInsets.zero,
                    title: const Text('Clean text under this region'),
                    value: current['clean'] == true,
                    onChanged: (v) {
                      update('clean', v);
                      if (v) update('restore_source', false);
                    },
                  ),
                  SwitchListTile(
                    contentPadding: EdgeInsets.zero,
                    title: const Text('Revert cleaned in this region'),
                    value: current['restore_source'] == true,
                    onChanged: (v) {
                      update('restore_source', v);
                      if (v) update('clean', false);
                    },
                  ),
                  Align(
                    alignment: Alignment.centerRight,
                    child: TextButton.icon(
                      onPressed: () {
                        final page = Map<String, dynamic>.from(
                          _pages[_pageIndex] as Map,
                        );
                        final notes = _annotations..removeAt(index);
                        page['qa_annotations'] = notes;
                        _pages[_pageIndex] = page;
                        _scheduleSave();
                        Navigator.pop(context);
                      },
                      icon: const Icon(
                        Icons.delete_outline,
                        color: Colors.redAccent,
                      ),
                      label: const Text(
                        'Delete note',
                        style: TextStyle(color: Colors.redAccent),
                      ),
                    ),
                  ),
                ],
              ),
            ),
          );
        },
      ),
    );
    controller.dispose();
  }

  Future<void> _export() async {
    _discardEmptyManualDraft();
    if (_dirty && !await _savePage()) return;
    if (!mounted || _busy || _saving || _dirty) return;
    await exportChapter(context, widget.job);
  }

  @override
  Widget build(BuildContext context) {
    final pageCount = _pages.length;
    final imagePath = _imagePath();
    final selected = _selectedBubble;
    return PopScope<Object?>(
      canPop: !_dirty && !_saving && !_busy,
      onPopInvokedWithResult: (didPop, result) async {
        if (!didPop && _dirty && !_saving) {
          _discardEmptyManualDraft();
          final saved = await _savePage();
          if (saved && mounted) Navigator.of(context).maybePop();
        }
      },
      child: Scaffold(
        backgroundColor: const Color(0xff111318),
        appBar: AppBar(
          backgroundColor: const Color(0xff191c22),
          titleSpacing: 4,
          leading: IconButton(
            icon: const Icon(Icons.arrow_back),
            onPressed: () async {
              _discardEmptyManualDraft();
              if (_dirty && !await _savePage()) return;
              if (mounted && !_busy) Navigator.of(context).maybePop();
            },
          ),
          title: Row(
            children: [
              Expanded(
                child: Text(
                  p.basename(widget.job).split('--').first,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    fontSize: 15,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
              const SizedBox(width: 8),
              Text(
                '${pageCount == 0 ? 0 : _pageIndex + 1} / $pageCount',
                style: const TextStyle(fontSize: 12, color: Color(0xffaab1bf)),
              ),
            ],
          ),
          actions: [
            IconButton(
              tooltip: 'Chapter review',
              onPressed: _busy ? null : _openChapterReview,
              icon: const Icon(Icons.rate_review_outlined),
            ),
            IconButton(
              tooltip: 'Save page',
              onPressed: _dirty && !_busy ? _savePage : null,
              icon: Icon(
                _dirty ? Icons.save_outlined : Icons.check,
                color: _dirty ? Colors.white : Colors.lightGreenAccent,
              ),
            ),
            IconButton(
              tooltip: 'Approve and export',
              onPressed: _busy ? null : _export,
              icon: const Icon(Icons.ios_share, color: Color(0xff55a8ff)),
            ),
          ],
        ),
        body: Column(
          children: [
            _variantBar(),
            Expanded(
              child: imagePath.isEmpty || _sourceSize.isEmpty
                  ? const Center(child: CircularProgressIndicator())
                  : LayoutBuilder(
                      builder: (context, constraints) {
                        final scale = math.min(
                          constraints.maxWidth / _sourceSize.width,
                          constraints.maxHeight / _sourceSize.height,
                        );
                        final width = _sourceSize.width * scale;
                        final height = _sourceSize.height * scale;
                        final imageSize = Size(width, height);
                        return Center(
                          child: InteractiveViewer(
                            panEnabled:
                                !_drawRegion &&
                                !_drawNote &&
                                _paintMode.isEmpty,
                            scaleEnabled:
                                !_drawRegion &&
                                !_drawNote &&
                                _paintMode.isEmpty,
                            transformationController: _zoom,
                            minScale: 1,
                            maxScale: 5,
                            boundaryMargin: const EdgeInsets.all(100),
                            child: GestureDetector(
                              behavior: HitTestBehavior.opaque,
                              onPanStart:
                                  (_drawRegion ||
                                      _drawNote ||
                                      _paintMode.isNotEmpty)
                                  ? (d) => setState(
                                      () => _drawStart = d.localPosition,
                                    )
                                  : null,
                              onPanUpdate:
                                  (_drawRegion ||
                                          _drawNote ||
                                          _paintMode.isNotEmpty) &&
                                      _drawStart != null
                                  ? (d) => setState(() {
                                      if (_paintMode.isNotEmpty) {
                                        if (_strokePreview.isEmpty)
                                          _strokePreview.add(_drawStart!);
                                        _strokePreview.add(d.localPosition);
                                      } else {
                                        _draftRect = Rect.fromPoints(
                                          _drawStart!,
                                          d.localPosition,
                                        );
                                      }
                                    })
                                  : null,
                              onPanEnd:
                                  (_drawRegion ||
                                          _drawNote ||
                                          _paintMode.isNotEmpty) &&
                                      _drawStart != null
                                  ? (_) {
                                      if (_paintMode.isNotEmpty)
                                        _finishStroke(imageSize);
                                      final rect = _draftRect;
                                      if (rect != null &&
                                          rect.width > 8 &&
                                          rect.height > 8) {
                                        final normalized = Rect.fromLTRB(
                                          (rect.left / width).clamp(0, 1),
                                          (rect.top / height).clamp(0, 1),
                                          (rect.right / width).clamp(0, 1),
                                          (rect.bottom / height).clamp(0, 1),
                                        );
                                        if (_drawNote) {
                                          _addAnnotation(normalized);
                                        } else {
                                          _addRegion(normalized);
                                        }
                                      }
                                      setState(() {
                                        _drawStart = null;
                                        _draftRect = null;
                                      });
                                    }
                                  : null,
                              child: SizedBox(
                                width: width,
                                height: height,
                                child: Stack(
                                  fit: StackFit.expand,
                                  children: [
                                    Image.file(
                                      File(imagePath),
                                      fit: BoxFit.fill,
                                      errorBuilder: (_, __, ___) =>
                                          const ColoredBox(
                                            color: Color(0xff20242b),
                                            child: Center(
                                              child: Text(
                                                'Page image unavailable',
                                              ),
                                            ),
                                          ),
                                    ),
                                    for (var i = 0; i < _bubbles.length; i++)
                                      _bubbleOverlay(i, _bubbles[i], imageSize),
                                    for (
                                      var ai = 0;
                                      ai < _annotations.length;
                                      ai++
                                    )
                                      Positioned(
                                        left:
                                            (_annotations[ai]['x'] as num? ??
                                                0) *
                                            width,
                                        top:
                                            (_annotations[ai]['y'] as num? ??
                                                0) *
                                            height,
                                        width:
                                            (_annotations[ai]['width']
                                                    as num? ??
                                                0) *
                                            width,
                                        height:
                                            (_annotations[ai]['height']
                                                    as num? ??
                                                0) *
                                            height,
                                        child: GestureDetector(
                                          onTap: () => _editAnnotation(ai),
                                          child: DecoratedBox(
                                            decoration: BoxDecoration(
                                              color: const Color(0x22ffb74d),
                                              border: Border.all(
                                                color: Colors.orangeAccent,
                                              ),
                                            ),
                                          ),
                                        ),
                                      ),
                                    for (final point in _strokePreview)
                                      Positioned(
                                        left: point.dx - _brushSize / 2,
                                        top: point.dy - _brushSize / 2,
                                        width: _brushSize,
                                        height: _brushSize,
                                        child: IgnorePointer(
                                          child: DecoratedBox(
                                            decoration: BoxDecoration(
                                              color: _paintMode == 'cover'
                                                  ? Colors.white
                                                  : Colors.lightBlueAccent
                                                        .withValues(alpha: .45),
                                              shape: BoxShape.circle,
                                            ),
                                          ),
                                        ),
                                      ),
                                    if (_draftRect != null)
                                      Positioned.fromRect(
                                        rect: _draftRect!,
                                        child: DecoratedBox(
                                          decoration: BoxDecoration(
                                            color: const Color(0x332e91ff),
                                            border: Border.all(
                                              color: Colors.lightBlueAccent,
                                            ),
                                          ),
                                        ),
                                      ),
                                  ],
                                ),
                              ),
                            ),
                          ),
                        );
                      },
                    ),
            ),
          ],
        ),
        bottomNavigationBar: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            if (_status != 'Ready')
              Container(
                width: double.infinity,
                color: const Color(0xff191c22),
                padding: const EdgeInsets.symmetric(
                  horizontal: 14,
                  vertical: 5,
                ),
                child: Text(
                  _status,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    fontSize: 11,
                    color: Color(0xffaab1bf),
                  ),
                ),
              ),
            SafeArea(top: false, child: _bottomBar(pageCount)),
          ],
        ),
        floatingActionButton: selected == null
            ? null
            : FloatingActionButton.small(
                tooltip: 'Inspector',
                backgroundColor: const Color(0xff2588ee),
                onPressed: _openInspector,
                child: const Icon(Icons.tune),
              ),
        floatingActionButtonLocation: FloatingActionButtonLocation.endFloat,
      ),
    );
  }

  Future<void> _openChapterReview() async {
    final items = <Map<String, dynamic>>[];
    for (var i = 0; i < _pages.length; i++) {
      final page = Map<String, dynamic>.from(_pages[i] as Map);
      final bubbles = (page['bubbles'] as List?) ?? const [];
      for (var j = 0; j < bubbles.length; j++) {
        final b = bubbles[j] as Map;
        if (b['flagged'] == true ||
            b['needs_review'] == true ||
            (b['note'] ?? '').toString().isNotEmpty) {
          items.add({
            'page': i,
            'bubble': j,
            'title': '${b['note'] ?? b['translation'] ?? 'Flagged bubble'}',
          });
        }
      }
      final notes = (page['qa_annotations'] as List?) ?? const [];
      for (var j = 0; j < notes.length; j++) {
        final a = notes[j] as Map;
        items.add({
          'page': i,
          'annotation': j,
          'title': '${a['note'] ?? a['issue_type'] ?? 'Region note'}',
        });
      }
    }
    final item = await showModalBottomSheet<Map<String, dynamic>>(
      context: context,
      useSafeArea: true,
      isScrollControlled: true,
      backgroundColor: const Color(0xff1b1e24),
      builder: (context) => SizedBox(
        height: MediaQuery.sizeOf(context).height * .6,
        child: Column(
          children: [
            const Padding(
              padding: EdgeInsets.all(16),
              child: Text(
                'Chapter review',
                style: TextStyle(fontSize: 18, fontWeight: FontWeight.w600),
              ),
            ),
            Expanded(
              child: items.isEmpty
                  ? const Center(child: Text('No flags or notes'))
                  : ListView.builder(
                      itemCount: items.length,
                      itemBuilder: (context, i) => ListTile(
                        title: Text('Page ${(items[i]['page'] as int) + 1}'),
                        subtitle: Text(
                          '${items[i]['title']}',
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                        ),
                        onTap: () => Navigator.pop(context, items[i]),
                      ),
                    ),
            ),
          ],
        ),
      ),
    );
    if (item == null || !mounted) return;
    final page = item['page'] as int;
    if (page != _pageIndex) await _changePage(page);
    if (!mounted || page != _pageIndex) return;
    if (item['bubble'] is int) {
      _select(item['bubble'] as int);
      _openInspector();
    } else if (item['annotation'] is int) {
      _editAnnotation(item['annotation'] as int);
    }
  }

  Future<void> _openPages() async {
    final index = await showModalBottomSheet<int>(
      context: context,
      useSafeArea: true,
      isScrollControlled: true,
      backgroundColor: const Color(0xff1b1e24),
      builder: (context) => SizedBox(
        height: MediaQuery.sizeOf(context).height * .65,
        child: GridView.builder(
          padding: const EdgeInsets.all(12),
          gridDelegate: const SliverGridDelegateWithFixedCrossAxisCount(
            crossAxisCount: 3,
            childAspectRatio: .72,
            crossAxisSpacing: 8,
            mainAxisSpacing: 8,
          ),
          itemCount: _pages.length,
          itemBuilder: (context, i) {
            final path = _pathForPage(
              Map<String, dynamic>.from(_pages[i] as Map),
            );
            return InkWell(
              onTap: () => Navigator.pop(context, i),
              child: Column(
                children: [
                  Expanded(
                    child: path.isEmpty
                        ? const Icon(Icons.image_not_supported)
                        : Image.file(
                            File(path),
                            fit: BoxFit.contain,
                            cacheWidth: 180,
                            errorBuilder: (_, __, ___) =>
                                const Icon(Icons.broken_image),
                          ),
                  ),
                  Text(
                    'Page ${i + 1}',
                    style: TextStyle(
                      color: i == _pageIndex ? Colors.lightBlueAccent : null,
                    ),
                  ),
                ],
              ),
            );
          },
        ),
      ),
    );
    if (index != null && mounted) await _changePage(index);
  }

  Future<void> _paintTools() async {
    await showModalBottomSheet<void>(
      context: context,
      useSafeArea: true,
      backgroundColor: const Color(0xff1b1e24),
      builder: (context) => StatefulBuilder(
        builder: (context, refresh) => Padding(
          padding: const EdgeInsets.all(16),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Text('Brush size · ${_brushSize.round()}'),
              Slider(
                value: _brushSize,
                min: 4,
                max: 80,
                onChanged: (v) {
                  setState(() => _brushSize = v);
                  refresh(() {});
                },
              ),
              Wrap(
                spacing: 8,
                children: [
                  for (final mode in ['cover', 'eraser'])
                    FilledButton(
                      onPressed: () {
                        setState(() {
                          _paintMode = mode;
                          _drawRegion = false;
                          _drawNote = false;
                        });
                        Navigator.pop(context);
                      },
                      child: Text(
                        mode == 'cover' ? 'White brush' : 'Restore brush',
                      ),
                    ),
                  TextButton(
                    onPressed: () {
                      setState(() => _paintMode = '');
                      Navigator.pop(context);
                    },
                    child: const Text('Done'),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _variantBar() => Container(
    color: const Color(0xff202023),
    padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
    child: Row(
      children: [
        Expanded(
          child: DropdownButtonHideUnderline(
            child: DropdownButton<String>(
              value: _variant,
              isExpanded: true,
              items: [
                for (final v in ['Source', 'Cleaned', 'Rendered'])
                  DropdownMenuItem(
                    value: v,
                    child: Text(v, style: const TextStyle(fontSize: 14)),
                  ),
              ],
              onChanged: (v) {
                if (v != null) {
                  setState(() => _variant = v);
                  _resolveImageSize();
                }
              },
            ),
          ),
        ),
        TextButton.icon(
          onPressed: _busy
              ? null
              : () => setState(() {
                  _drawRegion = !_drawRegion;
                  _manual = false;
                  _drawNote = false;
                  _paintMode = '';
                }),
          icon: Icon(
            _drawRegion && !_manual ? Icons.close : Icons.crop_free,
            size: 17,
          ),
          label: Text(_drawRegion && !_manual ? 'Cancel' : 'Segment'),
        ),
        IconButton(
          tooltip: 'Region note',
          onPressed: _busy
              ? null
              : () => setState(() {
                  _drawNote = !_drawNote;
                  _drawRegion = false;
                  _manual = false;
                  _paintMode = '';
                }),
          icon: Icon(_drawNote ? Icons.close : Icons.sticky_note_2_outlined),
        ),
        IconButton(
          tooltip: 'Brush and restore',
          onPressed: _busy ? null : _paintTools,
          icon: Icon(
            _paintMode == 'eraser'
                ? Icons.auto_fix_normal
                : Icons.brush_outlined,
            color: _paintMode.isNotEmpty ? Colors.lightBlueAccent : null,
          ),
        ),
      ],
    ),
  );

  Widget _bottomBar(int count) => Container(
    height: 52,
    decoration: const BoxDecoration(
      color: Color(0xff191c22),
      border: Border(top: BorderSide(color: Color(0xff2c313b))),
    ),
    child: Row(
      children: [
        IconButton(
          onPressed: !_busy && _pageIndex > 0
              ? () => _changePage(_pageIndex - 1)
              : null,
          icon: const Icon(Icons.chevron_left),
        ),
        Expanded(
          child: Center(
            child: TextButton.icon(
              onPressed: _busy || count == 0 ? null : _openPages,
              icon: const Icon(Icons.grid_view, size: 16),
              label: Text('Page ${_pageIndex + 1} / $count'),
            ),
          ),
        ),
        IconButton(
          onPressed: !_busy && _pageIndex + 1 < count
              ? () => _changePage(_pageIndex + 1)
              : null,
          icon: const Icon(Icons.chevron_right),
        ),
        const VerticalDivider(indent: 10, endIndent: 10),
        IconButton(
          tooltip: 'Undo deleted box',
          onPressed: _removed.isEmpty ? null : _undoDelete,
          icon: const Icon(Icons.undo),
        ),
        IconButton(
          tooltip: 'Add text box',
          onPressed: _busy
              ? null
              : () => setState(() {
                  _drawRegion = !_manual || !_drawRegion;
                  _manual = _drawRegion;
                  _drawNote = false;
                  _paintMode = '';
                }),
          icon: const Icon(Icons.add_box_outlined),
        ),
      ],
    ),
  );

  Widget _bubbleOverlay(
    int index,
    Map<String, dynamic> bubble,
    Size imageSize,
  ) {
    final rect = _rectFor(bubble, _sourceSize);
    final selected = index == _selected;
    final flagged =
        bubble['auto_flagged'] == true ||
        (bubble['flagged'] == true && bubble['needs_review'] == true);
    final text =
        (selected
                ? _translation.text
                : bubble['translation'] ?? bubble['text'] ?? '')
            .toString();
    return Positioned(
      left: rect.left * imageSize.width,
      top: rect.top * imageSize.height,
      width: rect.width * imageSize.width,
      height: rect.height * imageSize.height,
      child: GestureDetector(
        onTap: () {
          if (!_busy && !_drawRegion && !_drawNote && _paintMode.isEmpty) {
            _select(index);
            _openInspector();
          }
        },
        child: Container(
          alignment: Alignment.center,
          decoration: BoxDecoration(
            color:
                _dirty &&
                    _variant == 'Rendered' &&
                    bubble['manual'] == true &&
                    text.isNotEmpty
                ? (_ink == 'white'
                      ? const Color(0xff22252b)
                      : const Color(0xfffafafa))
                : Colors.transparent,
            border: Border.all(
              color: flagged
                  ? Colors.orangeAccent
                  : selected
                  ? const Color(0xff44a6ff)
                  : const Color(0x995da5d8),
              width: selected ? 2 : 1,
            ),
            borderRadius: BorderRadius.circular(3),
          ),
          child: Visibility(
            visible:
                _dirty && _variant == 'Rendered' && bubble['manual'] == true,
            child: Text(
              text,
              softWrap: true,
              maxLines: null,
              textAlign: TextAlign.center,
              overflow: TextOverflow.clip,
              style: TextStyle(
                color: (bubble['text_color'] ?? _ink) == 'white'
                    ? Colors.white
                    : Colors.black,
                fontSize: math.max(
                  7,
                  ((bubble['font_size'] as num?)?.toDouble() ?? 24) *
                      (imageSize.width / _sourceSize.width),
                ),
                height: 1.08,
              ),
            ),
          ),
        ),
      ),
    );
  }

  void _openInspector() {
    showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      backgroundColor: const Color(0xff1b1e24),
      useSafeArea: true,
      builder: (context) => StatefulBuilder(
        builder: (context, modalSetState) {
          _inspectorRefresh = modalSetState;
          final bubble = _selectedBubble;
          if (bubble == null) return const SizedBox.shrink();
          final sourceOcr = (bubble['source_ocr'] ?? '').toString();
          final source = (bubble['source_text'] ?? '').toString();
          return SafeArea(
            top: false,
            child: Padding(
              padding: EdgeInsets.fromLTRB(
                18,
                12,
                18,
                18 + MediaQuery.viewInsetsOf(context).bottom,
              ),
            child: SingleChildScrollView(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: [
                  Row(
                    children: [
                      const Expanded(
                        child: Text(
                          'Inspector',
                          style: TextStyle(
                            fontSize: 18,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ),
                      TextButton(
                        onPressed: () => Navigator.pop(context),
                        child: const Text('Done'),
                      ),
                    ],
                  ),
                  _fieldLabel('Variant'),
                  DropdownButtonFormField<String>(
                    initialValue: _variant,
                    dropdownColor: const Color(0xff292e37),
                    items: ['Source', 'Cleaned', 'Rendered']
                        .map((v) => DropdownMenuItem(value: v, child: Text(v)))
                        .toList(),
                    onChanged: (v) {
                      if (v != null) {
                        setState(() => _variant = v);
                        _resolveImageSize();
                      }
                    },
                  ),
                  const SizedBox(height: 10),
                  _fieldLabel('Color palette'),
                  Wrap(
                    spacing: 8,
                    children: [
                      for (final color in [Colors.black, Colors.white])
                        InkWell(
                          onTap: () {
                            setState(
                              () => _ink = color == Colors.white
                                  ? 'white'
                                  : 'black',
                            );
                            _updateBubble((b) => b['text_color'] = _ink);
                            modalSetState(() {});
                          },
                          child: CircleAvatar(
                            radius: 12,
                            backgroundColor: color,
                            child:
                                (_ink == 'white' && color == Colors.white) ||
                                    (_ink == 'black' && color == Colors.black)
                                ? const Icon(
                                    Icons.check,
                                    size: 13,
                                    color: Colors.lightBlueAccent,
                                  )
                                : null,
                          ),
                        ),
                    ],
                  ),
                  const SizedBox(height: 10),
                  _fieldLabel('Font size · ${_fontSize.round()} px'),
                  Slider(
                    value: _fontSize.clamp(8, 72),
                    min: 8,
                    max: 72,
                    divisions: 64,
                    onChanged: (v) {
                      setState(() => _fontSize = v);
                      _updateBubble((b) {
                        b['font_size'] = v.round();
                        b['_editor_font_size_override'] = v.round();
                      });
                      modalSetState(() {});
                    },
                  ),
                  _fieldLabel('Position and size'),
                  Wrap(
                    spacing: 4,
                    children: [
                      for (final entry in <(IconData, Offset)>[
                        (Icons.arrow_left, const Offset(-8, 0)),
                        (Icons.arrow_right, const Offset(8, 0)),
                        (Icons.arrow_upward, const Offset(0, -8)),
                        (Icons.arrow_downward, const Offset(0, 8)),
                      ])
                        IconButton(
                          tooltip: 'Move box',
                          icon: Icon(entry.$1),
                          onPressed: () {
                            _moveBubbleBy(entry.$2, _sourceSize);
                            _scheduleSave();
                            modalSetState(() {});
                          },
                        ),
                      IconButton(
                        tooltip: 'Shrink box',
                        icon: const Icon(Icons.fullscreen_exit),
                        onPressed: () {
                          _moveBubbleBy(
                            const Offset(-12, -12),
                            _sourceSize,
                            resize: true,
                          );
                          _scheduleSave();
                          modalSetState(() {});
                        },
                      ),
                      IconButton(
                        tooltip: 'Grow box',
                        icon: const Icon(Icons.fullscreen),
                        onPressed: () {
                          _moveBubbleBy(
                            const Offset(12, 12),
                            _sourceSize,
                            resize: true,
                          );
                          _scheduleSave();
                          modalSetState(() {});
                        },
                      ),
                    ],
                  ),
                  if (sourceOcr.isNotEmpty) ...[
                    _fieldLabel('Raw OCR'),
                    _readOnlyText(sourceOcr),
                  ],
                  if (source.isNotEmpty) ...[
                    _fieldLabel('Source text'),
                    _readOnlyText(source),
                  ],
                  _fieldLabel('Review note'),
                  TextField(
                    controller: _note,
                    minLines: 1,
                    maxLines: 3,
                    decoration: const InputDecoration(
                      hintText: 'Why does this need review?',
                      filled: true,
                    ),
                    onChanged: (v) => _updateBubble((b) => b['note'] = v),
                  ),
                  const SizedBox(height: 8),
                  _fieldLabel('Translation'),
                  TextField(
                    controller: _translation,
                    minLines: 2,
                    maxLines: 6,
                    decoration: const InputDecoration(
                      filled: true,
                      border: OutlineInputBorder(),
                    ),
                    onChanged: (v) {
                      _updateBubble((b) {
                        if (v.trim().isEmpty) return;
                        if (b['keep_source'] == true ||
                            b['preserve_source'] == true ||
                            b['preserve_by_default'] == true) {
                          b['manual'] = true;
                          b['source_repair_bbox'] ??=
                              b['text_bbox'] ?? b['bbox'];
                          b['keep_source'] = false;
                          b['preserve_source'] = false;
                          b['preserve_by_default'] = false;
                        }
                        b['translation'] = v;
                        b['text'] = v;
                        b['render_dirty'] = true;
                      });
                      modalSetState(() {});
                    },
                  ),
                  const SizedBox(height: 8),
                  if (_busy)
                    const Padding(
                      padding: EdgeInsets.only(bottom: 8),
                      child: LinearProgressIndicator(),
                    ),
                  if (_status != 'Ready')
                    Padding(
                      padding: const EdgeInsets.only(bottom: 8),
                      child: Text(
                        _status,
                        style: const TextStyle(
                          fontSize: 12,
                          color: Color(0xffaab1bf),
                        ),
                      ),
                    ),
                  Row(
                    children: [
                      Expanded(
                        child: OutlinedButton.icon(
                          onPressed: _busy
                              ? null
                              : () => _recognizeSelection(translate: false),
                          icon: const Icon(Icons.document_scanner, size: 16),
                          label: const Text('OCR only'),
                        ),
                      ),
                      const SizedBox(width: 8),
                      Expanded(
                        child: FilledButton.icon(
                          onPressed: _busy
                              ? null
                              : () => _recognizeSelection(translate: true),
                          icon: const Icon(Icons.translate, size: 16),
                          label: const Text('OCR + translate'),
                        ),
                      ),
                    ],
                  ),
                  SwitchListTile(
                    contentPadding: EdgeInsets.zero,
                    value: _revertCleaned,
                    title: const Text(
                      'Revert cleaned area on delete',
                      style: TextStyle(fontSize: 13),
                    ),
                    onChanged: (v) {
                      setState(() => _revertCleaned = v);
                      modalSetState(() {});
                    },
                  ),
                  Row(
                    children: [
                      Expanded(
                        child: OutlinedButton.icon(
                          onPressed: _dirty
                              ? () async {
                                  await _savePage();
                                }
                              : null,
                          icon: const Icon(Icons.save_outlined),
                          label: const Text('Save now'),
                        ),
                      ),
                      const SizedBox(width: 8),
                      Expanded(
                        child: TextButton.icon(
                          onPressed: () {
                            _deleteSelected();
                            Navigator.pop(context);
                          },
                          icon: const Icon(
                            Icons.delete_outline,
                            color: Colors.redAccent,
                          ),
                          label: const Text(
                            'Delete box',
                            style: TextStyle(color: Colors.redAccent),
                          ),
                        ),
                      ),
                    ],
                  ),
                ],
              ),
            ),
            ),
          );
        },
      ),
    ).whenComplete(() => _inspectorRefresh = null);
  }

  Widget _fieldLabel(String label) => Padding(
    padding: const EdgeInsets.only(top: 8, bottom: 5),
    child: Text(
      label,
      style: const TextStyle(fontSize: 12, color: Color(0xffaab1bf)),
    ),
  );

  Widget _readOnlyText(String text) => Container(
    width: double.infinity,
    padding: const EdgeInsets.all(10),
    decoration: BoxDecoration(
      color: const Color(0xff252a32),
      borderRadius: BorderRadius.circular(8),
    ),
    child: SelectableText(
      text,
      style: const TextStyle(color: Color(0xffd8dce4), fontSize: 13),
    ),
  );
}
