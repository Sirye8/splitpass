import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:splitpass/core/profile.dart';
import 'package:splitpass/core/targets.dart';
import 'package:splitpass/engines/engine.dart';
import 'package:splitpass/engines/tunnel/singbox_engine.dart';
import 'package:splitpass/warp/warp_client.dart';
import 'package:splitpass/warp/warp_identity.dart';

import '../../support/fake_process.dart';

final identity = WarpIdentity(
  id: 'test-device',
  token: 'test-token',
  privateKey: base64Encode(List.filled(32, 1)),
  peerPublicKey: base64Encode(List.filled(32, 2)),
  addressV4: '172.16.0.2',
  addressV6: '2606:4700:110:8a36::2',
  reserved: [1, 2, 3],
);

final profile = Profile(
  mode: Mode.full,
  processes: ['robloxplayerbeta.exe'],
  domains: ['roblox.com'],
);

void main() {
  late Directory temp;
  late List<FakeProcess> started;
  late List<List<String>> args;
  late List<WarpEndpoint> remembered;
  late bool Function(int attempt) warpOn;
  late bool adapterUp;
  late bool adapterSticks;
  late IdentitySource identitySource;

  setUp(() async {
    temp = await Directory.systemTemp.createTemp('splitpass_sb');
    File('${temp.path}/sing-box.exe').writeAsStringSync('');
    started = [];
    args = [];
    remembered = [];
    warpOn = (_) => true;
    adapterUp = false;
    adapterSticks = false;
    identitySource = () async => identity;
  });
  tearDown(() => temp.delete(recursive: true));

  SingBoxEngine engine({bool elevated = true}) => SingBoxEngine(
        identity: () => identitySource(),
        onEndpoint: remembered.add,
        engineFolder: temp.path,
        dataFolder: '${temp.path}/data',
        elevated: () => elevated,
        startGrace: const Duration(milliseconds: 20),
        healthTimeout: const Duration(milliseconds: 120),
        healthEvery: const Duration(milliseconds: 20),
        adapterRemoveWait: const Duration(milliseconds: 60),
        adapterPresent: () async => adapterUp,
        starter: (exe, arguments, {workingDirectory}) async {
          args.add(arguments);
          final p = FakeProcess(100 + started.length);
          started.add(p);
          adapterUp = true;
          unawaited(p.exitCode.then((_) {
            if (!adapterSticks) adapterUp = false;
          }));
          return p;
        },
        fetchTrace: (url, timeout) async {
          // Which sing-box is running decides the answer.
          return warpOn(started.length) ? 'loc=NL\nwarp=on\n' : 'warp=off\n';
        },
      );

  test('connects, remembers the endpoint, and cleans up on stop', () async {
    final e = engine();
    final states = <EngineState>[];
    e.state.listen(states.add);
    await e.start(profile);

    expect(e.current, EngineState.running);
    expect(remembered, [warpEndpoints.first]);
    expect(args.single, ['run', '-c', e.configPath, '--disable-color']);
    final config = File(e.configPath).readAsStringSync();
    expect(config, contains('robloxplayerbeta.exe'));

    await e.stop();
    expect(e.current, EngineState.stopped);
    expect(File(e.configPath).existsSync(), isFalse,
        reason: 'the private key does not stay on disk');
    expect(states, [
      EngineState.starting,
      EngineState.running,
      EngineState.stopping,
      EngineState.stopped,
    ], reason: 'running only once the health check passed');
    await e.dispose();
  });

  test('falls through to the next endpoint when one never says warp=on',
      () async {
    warpOn = (n) => n >= 3;
    final e = engine();
    await e.start(profile);
    expect(e.current, EngineState.running);
    expect(started.length, 3);
    expect(started[0].killed && started[1].killed, isTrue);
    expect(remembered, [warpEndpoints[2]]);
    expect(e.endpoint, warpEndpoints[2]);
    await e.dispose();
  });

  test('starts with the remembered endpoint', () async {
    final e = engine();
    await e.start(Profile(
      mode: Mode.full,
      domains: ['roblox.com'],
      endpoint: warpEndpoints[3],
    ));
    expect(remembered, [warpEndpoints[3]]);
    expect(File(e.configPath).readAsStringSync(),
        contains('"port": ${warpEndpoints[3].port}'));
    await e.dispose();
  });

  test('gives up with a plain message when no endpoint works', () async {
    warpOn = (_) => false;
    final e = engine();
    await e.start(profile);
    expect(e.current, EngineState.failed);
    expect(e.failure, contains('None of the WARP endpoints answered'));
    expect(started.length, warpEndpoints.length);
    expect(started.every((p) => p.killed), isTrue);
    expect(File(e.configPath).existsSync(), isFalse);
    await e.dispose();
  });

  test('refuses to start without targets, admin or the binary', () async {
    final empty = engine();
    await empty.start(Profile(mode: Mode.full));
    expect(empty.failure, contains('at least one app or website'));

    final user = engine(elevated: false);
    await user.start(profile);
    expect(user.failure, contains('administrator'));

    File('${temp.path}/sing-box.exe').deleteSync();
    final missing = engine();
    await missing.start(profile);
    expect(missing.failure, contains('sing-box is missing'));
    expect(started, isEmpty);
  });

  test('explains when WARP cannot be set up', () async {
    identitySource = () async => throw WarpUnreachable('timeout');
    final e = engine();
    await e.start(profile);
    expect(e.current, EngineState.failed);
    expect(e.failure, contains("Couldn't reach Cloudflare"));
    expect(started, isEmpty);
  });

  test('a crash after connecting is reported and the config removed',
      () async {
    final e = engine();
    await e.start(profile);
    // Keep crashing so the supervisor runs out of restarts.
    final sub = e.state.listen((_) {});
    for (var i = 0; i < 10 && e.current != EngineState.failed; i++) {
      started.last.exit(1);
      await Future<void>.delayed(const Duration(seconds: 1));
    }
    expect(e.current, EngineState.failed);
    await Future<void>.delayed(const Duration(milliseconds: 50));
    expect(File(e.configPath).existsSync(), isFalse);
    await sub.cancel();
    await e.dispose();
  }, timeout: const Timeout(Duration(seconds: 60)));

  test('a stop while still checking endpoints wins', () async {
    warpOn = (_) => false;
    final e = engine();
    final starting = e.start(profile);
    await Future<void>.delayed(const Duration(milliseconds: 60));
    await e.stop();
    await starting;
    expect(e.current, EngineState.stopped);
    expect(remembered, isEmpty);
    await e.dispose();
  });

  test('a leftover adapter after stop is reported', () async {
    final e = engine();
    await e.start(profile);
    // The process dies but its adapter stays behind.
    adapterSticks = true;
    await e.stop();
    expect(e.current, EngineState.failed);
    expect(e.failure, contains('network adapter is still there'));
    await e.dispose();
  });
}
