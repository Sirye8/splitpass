import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:splitpass/core/targets.dart';
import 'package:splitpass/engines/engine.dart';
import 'package:splitpass/main.dart';
import 'package:splitpass/ui/app_model.dart';
import 'package:splitpass/ui/home/connect_button.dart';
import 'package:splitpass/ui/shell.dart';
import 'package:splitpass/ui/strings.dart';

final roblox = Target(
  id: 'roblox',
  name: 'Roblox',
  processes: ['RobloxPlayerBeta.exe'],
  domains: ['roblox.com'],
  builtIn: true,
);

const step = Duration(milliseconds: 50);

/// Flutter's built-in accessibility checks, on every screen and in both
/// themes: WCAG AA text contrast, 48px tap targets, labelled tap targets.
void main() {
  for (final theme in ['light', 'dark', 'pure black']) {
    final dark = theme != 'light';

    Future<(AppModel, FakeEngineController)> show(WidgetTester tester) async {
      tester.view.physicalSize = const Size(420, 640);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final engine = FakeEngineController(startDelay: step, stopDelay: step);
      final model = AppModel(engine: engine, presets: [roblox]);
      addTearDown(() async {
        model.dispose();
        await engine.dispose();
      });
      await tester.pumpWidget(
        MaterialApp(
          theme: SplitPassApp.theme(null, Brightness.light),
          darkTheme: SplitPassApp.theme(
            null,
            Brightness.dark,
            pureBlack: theme == 'pure black',
          ),
          themeMode: dark ? ThemeMode.dark : ThemeMode.light,
          home: Shell(model: model, version: '0.1', pickExe: () async => null),
        ),
      );
      await tester.pump();
      return (model, engine);
    }

    Future<void> checkAll(WidgetTester tester) async {
      await expectLater(tester, meetsGuideline(textContrastGuideline));
      await expectLater(tester, meetsGuideline(androidTapTargetGuideline));
      await expectLater(tester, meetsGuideline(labeledTapTargetGuideline));
    }

    Future<void> settle(WidgetTester tester) async {
      await tester.pump();
      await tester.pump(const Duration(seconds: 1));
    }

    testWidgets('home, every state ($theme)', (tester) async {
      final handle = tester.ensureSemantics();
      final (model, engine) = await show(tester);
      await checkAll(tester); // first run

      model.setPreset(roblox, true);
      await settle(tester);
      await checkAll(tester); // off

      await tester.tap(find.byType(ConnectButton));
      await tester.pump(step * 2);
      await settle(tester);
      await checkAll(tester); // on

      engine.crash('sing-box stopped.');
      await settle(tester);
      await checkAll(tester); // error
      handle.dispose();
    });

    testWidgets('apps and settings ($theme)', (tester) async {
      final handle = tester.ensureSemantics();
      final (model, _) = await show(tester);
      model
        ..setPreset(roblox, true)
        ..addWebsite('example.com');
      await tester.tap(find.text(S.apps));
      await settle(tester);
      await checkAll(tester);

      await tester.tap(find.text(S.settings));
      await settle(tester);
      await checkAll(tester);
      handle.dispose();
    });
  }

  testWidgets('Connect works from the keyboard', (tester) async {
    tester.view.physicalSize = const Size(420, 640);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final engine = FakeEngineController(startDelay: step, stopDelay: step);
    final model = AppModel(engine: engine, presets: [roblox])
      ..setPreset(roblox, true);
    await tester.pumpWidget(
      MaterialApp(
        theme: SplitPassApp.theme(null, Brightness.light),
        home: Shell(model: model, version: '0.1', pickExe: () async => null),
      ),
    );
    await tester.pump();

    // Tab until the disc's ink well has focus, then press Enter.
    for (var i = 0; i < 12; i++) {
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      await tester.pump();
      final focused = FocusManager.instance.primaryFocus?.context;
      if (focused != null &&
          focused.findAncestorWidgetOfExactType<ConnectButton>() != null) {
        break;
      }
    }
    expect(
      FocusManager.instance.primaryFocus?.context
          ?.findAncestorWidgetOfExactType<ConnectButton>(),
      isNotNull,
      reason: 'the Connect disc is reachable with Tab',
    );
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump(step * 2);
    await tester.pump(const Duration(milliseconds: 500));
    expect(model.state, EngineState.running);

    model.dispose();
    await engine.dispose();
  });
}
