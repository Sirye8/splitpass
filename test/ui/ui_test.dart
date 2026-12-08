import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:splitpass/core/targets.dart';
import 'package:splitpass/core/settings_store.dart';
import 'package:splitpass/engines/diagnostics.dart';
import 'package:splitpass/engines/engine.dart';
import 'package:splitpass/main.dart';
import 'package:splitpass/ui/app_model.dart';
import 'package:splitpass/ui/home/connect_button.dart';
import 'package:splitpass/ui/home/route_map.dart';
import 'package:splitpass/ui/settings/settings_page.dart';
import 'package:splitpass/ui/shell.dart';
import 'package:splitpass/ui/strings.dart';

final roblox = Target(
  id: 'roblox',
  name: 'Roblox',
  processes: ['RobloxPlayerBeta.exe'],
  domains: ['roblox.com'],
  builtIn: true,
);
final discord = Target(
  id: 'discord',
  name: 'Discord',
  processes: ['Discord.exe'],
  domains: ['discord.com'],
  builtIn: true,
);

const step = Duration(milliseconds: 50);

void main() {
  late FakeEngineController engine;
  late AppModel model;

  setUp(() {
    engine = FakeEngineController(startDelay: step, stopDelay: step);
    model = AppModel(engine: engine, presets: [discord, roblox]);
  });
  tearDown(() async {
    model.dispose();
    await engine.dispose();
  });

  Future<void> show(WidgetTester tester,
      {bool dark = false, bool noMotion = false, String? picked}) async {
    tester.view.physicalSize = const Size(420, 640);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(MediaQuery(
      data: MediaQueryData(
        size: const Size(420, 640),
        disableAnimations: noMotion,
      ),
      child: MaterialApp(
        theme: SplitPassApp.theme(null, Brightness.light),
        darkTheme: SplitPassApp.theme(null, Brightness.dark),
        themeMode: dark ? ThemeMode.dark : ThemeMode.light,
        home: Shell(model: model, version: '0.1', pickExe: () async => picked),
      ),
    ));
    await tester.pump();
  }

  EngineState shownState(WidgetTester tester) =>
      tester.widget<ConnectButton>(find.byType(ConnectButton)).state;

  testWidgets('first run: nothing picked, Connect disabled, Open Apps works',
      (tester) async {
    await show(tester);
    expect(tester.widget<ConnectButton>(find.byType(ConnectButton)).enabled,
        isFalse);
    expect(find.text(S.noTargetsTitle), findsOneWidget);
    expect(find.text(S.nothingPicked), findsOneWidget);

    await tester.ensureVisible(find.text(S.openApps));
    await tester.pump();
    await tester.tap(find.text(S.openApps));
    await tester.pumpAndSettle();
    expect(find.text(S.presets), findsOneWidget);
  });

  testWidgets('connect, connected, disconnect', (tester) async {
    model.setPreset(roblox, true);
    await show(tester);
    expect(find.text(S.statusOff), findsOneWidget);
    expect(find.text('Roblox'), findsOneWidget);

    await tester.tap(find.byType(ConnectButton));
    await tester.pump();
    expect(shownState(tester), EngineState.starting);
    expect(find.text(S.connecting), findsOneWidget);

    await tester.pump(step * 2);
    await tester.pump(const Duration(milliseconds: 500));
    expect(shownState(tester), EngineState.running);
    expect(find.text(S.connected), findsOneWidget);
    expect(find.text(S.statusOn), findsOneWidget);
    expect(model.connectedAt, isNotNull);

    await tester.tap(find.byType(ConnectButton));
    await tester.pump(step * 2);
    await tester.pump(const Duration(milliseconds: 500));
    expect(shownState(tester), EngineState.stopped);
    expect(find.text(S.statusOff), findsOneWidget);
  });

  testWidgets('a failed start shows the reason and the next things to try',
      (tester) async {
    model.setPreset(roblox, true);
    engine.failWith = 'The WARP endpoint did not answer.';
    await show(tester);
    await tester.tap(find.byType(ConnectButton));
    await tester.pump(step * 2);
    await tester.pump(const Duration(milliseconds: 500));

    expect(shownState(tester), EngineState.failed);
    expect(find.textContaining('The WARP endpoint did not answer.'), findsOneWidget);
    expect(find.text(S.retry), findsWidgets);

    // The card's "Use light mode" (the mode note has one too).
    await tester.ensureVisible(find.text(S.useLight).last);
    await tester.pump();
    await tester.tap(find.text(S.useLight).last);
    await tester.pump(step * 2);
    await tester.pump(const Duration(milliseconds: 500));
    expect(model.lightMode, isTrue);
    expect(find.text(S.lightNote), findsOneWidget);
  });

  testWidgets('a crash while connected turns into the error card',
      (tester) async {
    model.setPreset(roblox, true);
    await show(tester);
    await tester.tap(find.byType(ConnectButton));
    await tester.pump(step * 2);
    engine.crash('sing-box stopped.');
    await tester.pump(const Duration(milliseconds: 500));
    expect(find.text(S.statusFailed), findsOneWidget);
  });

  testWidgets('the mode can only change while disconnected', (tester) async {
    model.setPreset(roblox, true);
    await show(tester);
    await tester.tap(find.byType(ConnectButton));
    await tester.pump(step * 2);
    await tester.pump(const Duration(milliseconds: 500));
    final button = tester.widget<TextButton>(
        find.widgetWithText(TextButton, S.useLight));
    expect(button.onPressed, isNull);
    await tester.tap(find.byType(ConnectButton));
    await tester.pump(step * 2);
    await tester.pump(const Duration(milliseconds: 500));
  });

  testWidgets('the route map lists picked apps and says what light mode does',
      (tester) async {
    model
      ..setPreset(roblox, true)
      ..setPreset(discord, true)
      ..addWebsite('example.com')
      ..addApp(r'C:\Games\mygame.exe');
    await show(tester);
    final map = tester.widget<RouteMap>(find.byType(RouteMap));
    expect(map.names, ['Discord', 'Roblox', 'example.com', 'Mygame']);
    expect(find.text('+2'), findsOneWidget);
    expect(
      tester.getSemantics(find.byType(RouteMap)).label,
      contains('go through WARP'),
    );

    model.setLightMode(true);
    await tester.pump(const Duration(milliseconds: 400));
    expect(
      tester.getSemantics(find.byType(RouteMap)).label,
      contains('Nothing is tunneled'),
    );
    // A program alone can't be helped in light mode.
    expect(tester.widget<RouteMap>(find.byType(RouteMap)).names,
        isNot(contains('Mygame')));
  });

  testWidgets('apps tab: presets, websites with validation, programs, remove',
      (tester) async {
    await show(tester, picked: r'C:\Games\Cool Game\CoolGame.exe');
    await tester.tap(find.text(S.apps));
    await tester.pumpAndSettle();

    await tester.tap(find.widgetWithText(SwitchListTile, 'Roblox'));
    await tester.pump();
    expect(model.isPresetOn(roblox), isTrue);

    await tester.enterText(find.byType(TextField), 'not a site');
    await tester.tap(find.text(S.addSite));
    await tester.pump();
    expect(find.text(S.siteInvalid), findsOneWidget);

    await tester.enterText(find.byType(TextField), 'https://Blocked.Example.com/x');
    await tester.tap(find.text(S.addSite));
    await tester.pumpAndSettle();
    expect(find.text('blocked.example.com'), findsWidgets);
    expect(find.text(S.siteInvalid), findsNothing);

    await tester.tap(find.text(S.addApp));
    await tester.pumpAndSettle();
    expect(find.text('Coolgame'), findsOneWidget);
    expect(find.text('coolgame.exe'), findsOneWidget);

    await tester.tap(find.byTooltip(S.remove('Coolgame')));
    await tester.pumpAndSettle();
    expect(find.text('Coolgame'), findsNothing);
    expect(model.settings.customTargets.map((t) => t.name),
        ['blocked.example.com']);
  });

  testWidgets('settings: theme, strategy, logs sheet', (tester) async {
    model.setPreset(roblox, true);
    await show(tester);
    await tester.tap(find.byType(ConnectButton));
    await tester.pump(step * 2);
    await tester.tap(find.text(S.settings));
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));

    await tester.tap(find.text(S.themeDark));
    await tester.pump();
    expect(model.settings.theme, ThemeMode.dark);

    await tester.scrollUntilVisible(find.text(S.viewLogs), 120,
        scrollable: find.descendant(
            of: find.byType(SettingsPage), matching: find.byType(Scrollable)).first);
    await tester.tap(find.text(S.viewLogs));
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    expect(find.text(S.logsTitle), findsOneWidget);
    expect(find.textContaining('fake engine'), findsWidgets);
  });

  testWidgets('with animations off, a connected screen settles',
      (tester) async {
    model.setPreset(roblox, true);
    await show(tester, noMotion: true, dark: true);
    await tester.tap(find.byType(ConnectButton));
    await tester.pump(step * 2);
    // Nothing repeats forever when Windows animations are off.
    await tester.pumpAndSettle();
    expect(shownState(tester), EngineState.running);
    await tester.tap(find.byType(ConnectButton));
    await tester.pump(step * 2);
    await tester.pumpAndSettle();
  });

  testWidgets('Check runs the checks and lists plain results',
      (tester) async {
    final checked = AppModel(
      engine: engine,
      presets: [discord, roblox],
      diagnostics: Diagnostics(
        lookup: (host) async => [InternetAddress('1.2.3.4')],
        get: (url, timeout) async => (200, ''),
      ),
    );
    model.dispose();
    model = checked..setPreset(roblox, true);
    await show(tester);
    await tester.ensureVisible(find.text(S.check));
    await tester.tap(find.text(S.check));
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    expect(find.text(S.checkTitle), findsOneWidget);
    expect(find.text('roblox.com opens'), findsOneWidget);
    expect(find.text('WARP not tested'), findsOneWidget);
    expect(find.text(S.checkAgain), findsOneWidget);
  });

  testWidgets('no Check button without diagnostics or targets',
      (tester) async {
    await show(tester);
    expect(find.text(S.check), findsNothing);
  });

  test('the endpoint that worked is remembered', () {
    model.rememberEndpoint(warpEndpoints[2]);
    expect(model.settings.endpoint, warpEndpoints[2]);
    expect(model.profile.endpoint, warpEndpoints[2]);
  });

  test('settings persist through the store', () async {
    // AppModel saves on every change when given a store.
    final saved = <Settings>[];
    final m = AppModel(
      engine: FakeEngineController(),
      presets: [roblox],
      store: _MemoryStore(saved),
    );
    m.setPreset(roblox, true);
    await Future<void>.delayed(Duration.zero);
    expect(saved.last.enabledPresets, {'roblox'});
    m.dispose();
  });
}

class _MemoryStore extends SettingsStore {
  _MemoryStore(this.saved);
  final List<Settings> saved;

  @override
  Future<void> save(Settings settings) async => saved.add(settings);
}
