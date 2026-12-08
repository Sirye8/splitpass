import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:splitpass/core/autostart.dart';
import 'package:splitpass/engines/engine.dart';
import 'package:splitpass/main.dart';
import 'package:splitpass/ui/app_model.dart';
import 'package:splitpass/ui/settings/settings_page.dart';
import 'package:splitpass/ui/strings.dart';

void main() {
  Future<AppModel> show(WidgetTester tester, {required int exitCode}) async {
    // Tall enough that every Startup switch is built without scrolling.
    tester.view.physicalSize = const Size(420, 1600);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final temp = Directory.systemTemp.createTempSync('startup');
    addTearDown(() => temp.deleteSync(recursive: true));
    final engine = FakeEngineController();
    final model = AppModel(
      engine: engine,
      presets: const [],
      autostart: Autostart(
        executable: r'C:\SplitPass\splitpass.exe',
        user: 'Sam',
        tempDir: temp,
        run: (exe, args) async =>
            (exitCode, exitCode == 0 ? '' : 'Access is denied.'),
      ),
    );
    addTearDown(() async {
      model.dispose();
      await engine.dispose();
    });
    await tester.pumpWidget(MaterialApp(
      theme: SplitPassApp.theme(null, Brightness.light),
      home: Scaffold(body: SettingsPage(model: model, version: '1.0')),
    ));
    await tester.pump();
    return model;
  }

  Future<void> tapText(WidgetTester tester, String text) async {
    final target = find.text(text);
    await tester.tap(target);
    // The task writes a real file, outside the fake clock.
    for (var i = 0; i < 5; i++) {
      await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 20)));
      await tester.pump();
    }
  }

  testWidgets('Start with Windows is saved once Windows accepts it',
      (tester) async {
    final model = await show(tester, exitCode: 0);
    await tapText(tester, S.startWithWindows);
    expect(model.settings.autostart, isTrue);
  });

  testWidgets('a refused task shows why and is not saved', (tester) async {
    final model = await show(tester, exitCode: 1);
    await tapText(tester, S.startWithWindows);
    await tester.pump(const Duration(milliseconds: 500));
    expect(model.settings.autostart, isFalse);
    expect(find.textContaining('Access is denied'), findsOneWidget);
  });

  testWidgets('tray and connect-on-start switches', (tester) async {
    final model = await show(tester, exitCode: 0);
    expect(model.settings.closeToTray, isTrue);
    await tapText(tester, S.closeToTray);
    expect(model.settings.closeToTray, isFalse);
    await tapText(tester, S.connectOnStart);
    expect(model.settings.connectOnStart, isTrue);
  });
}
