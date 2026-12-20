import 'dart:io';
import 'dart:convert';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:fukidashi/main.dart' as app;
import 'package:path/path.dart' as p;

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  setUp(() async {
    app.appDir = await Directory.systemTemp.createTemp('phone-');
    for (final folder in ['jobs', 'models', 'temp', 'cache', 'exports']) {
      await Directory(p.join(app.appDir.path, folder)).create();
    }
  });
  tearDown(() async {
    await app.library.clear();
    await app.appDir.delete(recursive: true);
  });
  test('index reset leaves checkpoint and pages intact', () async {
    final d = await Directory(
      p.join(app.appDir.path, 'jobs', 'chapter--1'),
    ).create();
    final manifest = await File(
      p.join(d.path, 'project.json'),
    ).writeAsString('{}');
    final library = app.ProjectLibrary();
    await library.register(d.path, automatic: true);
    await library.clear();
    expect(library.jobs, isEmpty);
    expect(await manifest.exists(), true);
    final after = app.ProjectLibrary();
    await after.load();
    expect(after.resume, d.path);
    await after.scan();
    expect(after.jobs, [d.path]);
    await after.complete(d.path);
    expect(after.resume, isNull);
    expect(
      after.owned(p.join(app.appDir.path, 'jobs', '..', 'outside')),
      false,
    );
  });
  test('catalog has pinned packs and relative paths', () async {
    final packs =
        jsonDecode(await rootBundle.loadString('assets/catalog.json')) as List;
    expect(packs.length, greaterThanOrEqualTo(10));
    for (final pack in packs) {
      for (final entry in pack['files']) {
        expect(entry['sha256'], matches(RegExp(r'^[0-9a-f]{64}$')));
        expect(p.isAbsolute(entry['path']), false);
        expect(p.split(entry['path']), isNot(contains('..')));
      }
    }
  });
  for (final width in [320.0, 390.0]) {
    testWidgets('translation and drawer on $width', (tester) async {
      tester.view.physicalSize = Size(width, 780);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      await tester.pumpWidget(const app.Fukidashi());
      await tester.pumpAndSettle();
      expect(find.text('Source Folder'), findsOneWidget);
      expect(tester.takeException(), isNull);
      await tester.tap(find.byIcon(Icons.menu));
      await tester.pumpAndSettle();
      expect(find.text('QA Editor'), findsOneWidget);
      expect(find.text('Models'), findsOneWidget);
      expect(tester.takeException(), isNull);
      await tester.pumpWidget(const SizedBox());
    });
  }
  testWidgets('English essentials include the Latin recognizer', (
    tester,
  ) async {
    await tester.pumpWidget(MaterialApp(home: app.ModelsScreen()));
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 120)),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.text('Install essentials'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('English').last);
    await tester.pumpAndSettle();
    expect(
      tester.widget<Text>(find.textContaining('Combined size')).data,
      contains('Latin languages'),
    );
    expect(find.textContaining('Combined size'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    await tester.pumpWidget(const SizedBox());
  });
  testWidgets('phone settings routes and canvas', (tester) async {
    tester.view.physicalSize = const Size(360, 740);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    app.settings.threads = 3;
    final job = app.appDir.path;
    await tester.runAsync(() async {
      await File(p.join(job, 'project.json')).writeAsString(
        jsonEncode({
          'pages': [
            {'image_path': 'test.png', 'bubbles': []},
          ],
        }),
      );
      await File('assets/fukidashi.png').copy(p.join(job, 'test.png'));
    });
    for (final page in [
      app.LanguageScreen(),
      app.ServicesScreen(),
      app.UpdatesScreen(),
      app.ModelsScreen(),
      app.QaEditor(job: job),
    ]) {
      await tester.pumpWidget(MaterialApp(home: page));
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 120)),
      );
      await tester.pump(const Duration(milliseconds: 300));
      await tester.pump();
      expect(tester.takeException(), isNull, reason: '$page');
    }
    await tester.pumpWidget(const SizedBox());
  });
}
