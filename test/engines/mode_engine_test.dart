import 'dart:async';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:splitpass/core/integrity.dart';
import 'package:splitpass/core/profile.dart';
import 'package:splitpass/engines/conflicts.dart';
import 'package:splitpass/engines/engine.dart';
import 'package:splitpass/engines/mode_engine.dart';
import 'package:splitpass/engines/warp_setup.dart';
import 'package:splitpass/warp/warp_client.dart';

const fast = Duration(milliseconds: 10);

final lightProfile = Profile(mode: Mode.light, domains: ['roblox.com']);
final fullProfile =
    Profile(mode: Mode.full, processes: ['game.exe'], domains: ['roblox.com']);

void main() {
  group('ModeEngine', () {
    late FakeEngineController light;
    late FakeEngineController full;

    setUp(() {
      light = FakeEngineController(startDelay: fast, stopDelay: fast);
      full = FakeEngineController(startDelay: fast, stopDelay: fast);
    });

    test('runs the engine for the profile mode', () async {
      final engine = ModeEngine(light: light, full: full);
      await engine.start(fullProfile);
      expect(engine.current, EngineState.running);
      expect(engine.activeMode, Mode.full);
      expect(full.current, EngineState.running);
      expect(light.current, EngineState.stopped);
      await engine.stop();
      expect(engine.current, EngineState.stopped);
      expect(full.current, EngineState.stopped);
      await engine.dispose();
    });

    test('never runs both: switching stops the other one first', () async {
      final engine = ModeEngine(light: light, full: full);
      final order = <String>[];
      light.state.listen((s) => order.add('light $s'));
      full.state.listen((s) => order.add('full $s'));

      await engine.start(lightProfile);
      // A stray light engine left on (e.g. after a crash of the app model).
      await engine.start(fullProfile); // ignored: already running
      expect(engine.activeMode, Mode.light);

      await engine.stop();
      await light.start(lightProfile); // something left it running
      order.clear();
      await engine.start(fullProfile);
      expect(order.indexOf('light EngineState.stopped'),
          lessThan(order.indexOf('full EngineState.starting')));
      expect(light.current, EngineState.stopped);
      expect(engine.current, EngineState.running);
      await engine.dispose();
    });

    test('a changed engine file stops the start before anything runs',
        () async {
      final checked = <String>[];
      final engine = ModeEngine(
        light: light,
        full: full,
        checkFiles: (name) async {
          checked.add(name);
          return name == 'sing-box' ? 'sing-box.exe has been changed.' : null;
        },
      );
      await engine.start(fullProfile);
      expect(engine.current, EngineState.failed);
      expect(engine.failure, 'sing-box.exe has been changed.');
      expect(full.current, EngineState.stopped);

      await engine.start(lightProfile);
      expect(engine.current, EngineState.running);
      expect(checked, ['sing-box', 'goodbyedpi']);
      await engine.dispose();
    });

    test('another VPN blocks full mode only', () async {
      final engine = ModeEngine(
        light: light,
        full: full,
        findConflicts: () => otherTunnels(
            list: () async => ['Ethernet', 'WireGuard Tunnel', 'SplitPass']),
      );
      await engine.start(fullProfile);
      expect(engine.current, EngineState.failed);
      expect(engine.failure, contains('WireGuard Tunnel'));
      expect(engine.failure, isNot(contains('SplitPass')));

      await engine.start(lightProfile);
      expect(engine.current, EngineState.running);
      await engine.dispose();
    });

    test('failures reach the screen as plain sentences', () async {
      final engine = ModeEngine(light: light, full: full);
      full.failWith = 'sing-box keeps stopping (exit code 1). It was '
          'restarted 3 times and did not recover.';
      await engine.start(fullProfile);
      expect(engine.failure, startsWith('The connection stopped'));

      await engine.stop();
      expect(engine.current, EngineState.stopped);
      expect(engine.failure, isNull);
      await engine.dispose();
    });

    test('an unexpected error fails safely instead of hanging', () async {
      final engine = ModeEngine(
        light: light,
        full: full,
        checkFiles: (_) async => throw const FileSystemException('locked'),
      );
      await engine.start(fullProfile);
      expect(engine.current, EngineState.failed);
      expect(engine.failure, startsWith('Something went wrong'));
      expect(engine.recentLog.join(' '), contains('locked'));
      expect(full.current, EngineState.stopped);
      await engine.dispose();
    });

    test('a stop during the switch wins', () async {
      final slowLight = FakeEngineController(
          startDelay: fast, stopDelay: const Duration(milliseconds: 200));
      final engine = ModeEngine(light: slowLight, full: full);
      await slowLight.start(lightProfile);
      final starting = engine.start(fullProfile);
      await Future<void>.delayed(const Duration(milliseconds: 20));
      await engine.stop();
      await starting;
      expect(engine.current, EngineState.stopped);
      expect(full.current, EngineState.stopped);
      await engine.dispose();
    });

    test('light mode waits for a GoodbyeDPI still on loan to WARP',
        () async {
      final engine = ModeEngine(light: light, full: full);
      final lightStates = <EngineState>[];
      light.state.listen(lightStates.add);
      // A cancelled full start left GoodbyeDPI helping the WARP API.
      await light.start(Profile(mode: Mode.light, domains: [warpApiDomain]));
      unawaited(Future<void>.delayed(
          const Duration(milliseconds: 60), light.stop)); // loan ends

      await engine.start(lightProfile);
      await pumpEventQueue();
      expect(engine.current, EngineState.running);
      expect(light.current, EngineState.running);
      expect(lightStates, [
        EngineState.starting, EngineState.running, // the loan
        EngineState.stopping, EngineState.stopped,
        EngineState.starting, EngineState.running, // the user's session
      ]);
      await engine.dispose();
    });

    test('a loan that never ends is stopped after the wait', () async {
      final engine = ModeEngine(
          light: light, full: full, borrowWait: const Duration(milliseconds: 50));
      await light.start(Profile(mode: Mode.light, domains: [warpApiDomain]));
      await engine.start(lightProfile);
      expect(engine.current, EngineState.running);
      expect(light.recentLog.where((l) => l.contains('stopped')), isNotEmpty);
      await engine.dispose();
    });

    test('a light engine borrowed for WARP does not show on screen',
        () async {
      final engine = ModeEngine(light: light, full: full);
      final seen = <EngineState>[];
      engine.state.listen(seen.add);
      // Full mode is on screen while GoodbyeDPI runs underneath it.
      final starting = engine.start(fullProfile);
      await light.start(lightProfile);
      await light.stop();
      await starting;
      expect(seen, [EngineState.starting, EngineState.running]);
      await engine.dispose();
    });
  });

  group('explainFailure', () {
    test('keeps plain engine messages', () {
      expect(explainFailure('Light mode needs at least one website.', []),
          'Light mode needs at least one website.');
    });

    test('reads raw failures from the log', () {
      const raw = 'sing-box keeps stopping (exit code 1).';
      expect(explainFailure(raw, ['FATAL: configure tun interface: failed']),
          contains('tunnel adapter'));
      expect(explainFailure(raw, ['Only one usage of each socket address']),
          contains('network port'));
      expect(
          explainFailure("Couldn't start GoodbyeDPI: Access is denied.", []),
          contains('administrator'));
      expect(explainFailure(raw, ['Error opening WinDivert: error 577']),
          contains('WinDivert'));
      expect(explainFailure(raw, ['something odd']),
          startsWith('The connection stopped'));
      expect(explainFailure(null, []), startsWith('The connection stopped'));
    });
  });

  group('warpThroughDpi', () {
    test('runs GoodbyeDPI only for the WARP API, then stops it', () async {
      final light = FakeEngineController(startDelay: fast, stopDelay: fast);
      late EngineState during;
      final result = await warpThroughDpi(light)(() async {
        during = light.current;
        return 42;
      });
      expect(result, 42);
      expect(during, EngineState.running);
      expect(light.current, EngineState.stopped);
    });

    test('stops GoodbyeDPI even when the registration fails', () async {
      final light = FakeEngineController(startDelay: fast, stopDelay: fast);
      await expectLater(
        warpThroughDpi(light)<int>(() async => throw WarpRejected('nope')),
        throwsA(isA<WarpRejected>()),
      );
      expect(light.current, EngineState.stopped);
    });

    test('checks GoodbyeDPI files before borrowing it', () async {
      final light = FakeEngineController(startDelay: fast, stopDelay: fast);
      await expectLater(
        warpThroughDpi(light, checkFiles: (_) async => 'changed')(
            () async => 1),
        throwsA(isA<WarpUnreachable>()),
      );
      expect(light.current, EngineState.stopped, reason: 'never started');
    });

    test('reports GoodbyeDPI not starting as WARP unreachable', () async {
      final light = FakeEngineController(startDelay: fast, stopDelay: fast)
        ..failWith = 'no admin';
      await expectLater(
        warpThroughDpi(light)(() async => 1),
        throwsA(isA<WarpUnreachable>()),
      );
    });
  });

  group('otherTunnels', () {
    test('spots VPN adapters by name and ignores ours', () async {
      final found = await otherTunnels(
        list: () async => [
          'Ethernet',
          'Wi-Fi',
          'SplitPass',
          'NordLynx',
          'OpenVPN Data Channel Offload',
          'Tailscale',
          'vEthernet (WSL)',
        ],
      );
      expect(found, ['NordLynx', 'OpenVPN Data Channel Offload', 'Tailscale']);
    });
  });

  group('EngineIntegrity', () {
    late Directory root;
    setUp(() async {
      root = await Directory.systemTemp.createTemp('splitpass_int');
      Directory('${root.path}/sing-box').createSync();
      File('${root.path}/sing-box/sing-box.exe').writeAsStringSync('binary');
    });
    tearDown(() => root.delete(recursive: true));

    test('reads the pins from engines.json', () {
      final integrity = EngineIntegrity.fromManifest(
        File('tools/engines.json').readAsStringSync(),
        enginesRoot: root.path,
      );
      expect(integrity.filesOf('goodbyedpi'), [
        'goodbyedpi/WinDivert.dll',
        'goodbyedpi/WinDivert64.sys',
        'goodbyedpi/goodbyedpi.exe',
      ]);
      expect(integrity.filesOf('sing-box'), ['sing-box/sing-box.exe']);
    });

    test('passes a matching file, hashes it once, catches a swap', () async {
      // sha256("binary")
      const good =
          '9a3a45d01531a20e89ac6ae10b0b0beb0492acd7216a368aa062d1a5fecaf9cd';
      final integrity = EngineIntegrity(
        pins: {'sing-box/sing-box.exe': good},
        enginesRoot: root.path,
      );
      expect(await integrity.check('sing-box'), isNull);

      var hashes = 0;
      final counting = EngineIntegrity(
        pins: {'sing-box/sing-box.exe': good},
        enginesRoot: root.path,
        hasher: (path) async {
          hashes++;
          return good;
        },
      );
      await counting.check('sing-box');
      await counting.check('sing-box');
      expect(hashes, 2, reason: 'every start hashes again, no cache to fool');

      File('${root.path}/sing-box/sing-box.exe')
          .writeAsStringSync('evil binary');
      expect(await integrity.check('sing-box'),
          contains('changed or damaged'));
    });

    test('a missing file is reported plainly', () async {
      final integrity = EngineIntegrity(
        pins: {'goodbyedpi/goodbyedpi.exe': 'x'},
        enginesRoot: root.path,
      );
      expect(await integrity.check('goodbyedpi'), contains('missing'));
    });
  });
}
