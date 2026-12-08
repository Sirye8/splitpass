import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:splitpass/core/profile.dart';
import 'package:splitpass/core/targets.dart';
import 'package:splitpass/engines/tunnel/singbox_config.dart';
import 'package:splitpass/warp/warp_identity.dart';

/// A made-up identity: valid shapes, no real account.
final identity = WarpIdentity(
  id: 'test-device',
  token: 'test-token',
  privateKey: base64Encode(List.filled(32, 1)),
  peerPublicKey: base64Encode(List.filled(32, 2)),
  addressV4: '172.16.0.2',
  addressV6: '2606:4700:110:8a36::2',
  reserved: [1, 2, 3],
);

const goldenPath = 'test/fixtures/singbox_golden.json';

void main() {
  final profile = Profile(
    mode: Mode.full,
    processes: ['discord.exe', 'robloxplayerbeta.exe'],
    domains: ['discord.gg', 'roblox.com'],
  );
  const endpoint = WarpEndpoint('engage.cloudflareclient.com', 2408);

  test('matches the golden config', () {
    final json = singBoxConfigJson(
        profile: profile, identity: identity, endpoint: endpoint);
    final golden = File(goldenPath);
    if (Platform.environment['UPDATE_GOLDENS'] == '1') {
      golden.writeAsStringSync(json);
    }
    expect(json, golden.readAsStringSync().replaceAll('\r\n', '\n'));
  });

  test('empty lists never become match-everything rules', () {
    final onlyApps = singBoxConfig(
      profile: Profile(mode: Mode.full, processes: ['game.exe']),
      identity: identity,
      endpoint: endpoint,
    );
    final route = onlyApps['route']! as Map<String, Object?>;
    final rules = (route['rules']! as List).cast<Map<String, Object?>>();
    for (final rule in rules) {
      for (final value in rule.values) {
        if (value is List) expect(value, isNotEmpty, reason: '$rule');
      }
    }
    expect(rules.where((r) => r.containsKey('domain_suffix')).length, 1,
        reason: 'only the app health-check rule has domains');
    final dns = onlyApps['dns']! as Map<String, Object?>;
    expect(dns['rules'], isEmpty);

    final onlySites = singBoxConfig(
      profile: Profile(mode: Mode.full, domains: ['example.com']),
      identity: identity,
      endpoint: endpoint,
    );
    final siteRules = ((onlySites['route']! as Map)['rules'] as List)
        .cast<Map<String, Object?>>();
    expect(
        siteRules.where((r) =>
            r.containsKey('process_path_regex') &&
            !r.containsKey('domain_suffix')),
        isEmpty);
  });

  test('programs match by file name, whatever the case', () {
    final pattern = processPathRegex(['robloxplayerbeta.exe', 'a+b.exe']);
    expect(pattern, startsWith('(?i)'));
    // Dart has no inline (?i); the flag stands in for it here.
    final re = RegExp(pattern.substring(4), caseSensitive: false);
    expect(
        re.hasMatch(r'C:\Users\x\AppData\Local\Roblox\Versions\v1\RobloxPlayerBeta.exe'),
        isTrue);
    expect(re.hasMatch(r'C:\Games\a+b.exe'), isTrue);
    expect(re.hasMatch(r'C:\Games\NotRobloxPlayerBeta.exe'), isFalse);
    expect(re.hasMatch(r'C:\Games\robloxplayerbeta.exe.bak'), isFalse);
    expect(re.hasMatch(r'C:\Games\aab.exe'), isFalse);
  });

  test('everything else goes direct and the tunnel never loops', () {
    final config = singBoxConfig(
        profile: profile, identity: identity, endpoint: endpoint);
    final route = config['route']! as Map<String, Object?>;
    expect(route['final'], 'direct');
    expect(route['auto_detect_interface'], isTrue);
    final tun = (config['inbounds']! as List).single as Map<String, Object?>;
    expect(tun['strict_route'], isTrue);
    expect(tun['address'], contains(startsWith('fdfe:')),
        reason: 'IPv6 is captured too, so it can not bypass the tunnel');
  });

  test('reads the trace', () {
    expect(traceSaysWarp('fl=1\nloc=DE\nwarp=on\n'), isTrue);
    expect(traceSaysWarp('warp=plus\n'), isTrue);
    expect(traceSaysWarp('warp=off\n'), isFalse);
    expect(traceSaysWarp('nothing'), isFalse);
    expect(traceLocation('ip=1.2.3.4\nloc=NL\n'), 'NL');
    expect(traceLocation('loc=\n'), isNull);
  });
}
