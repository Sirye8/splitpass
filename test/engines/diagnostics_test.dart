import 'dart:async';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:splitpass/core/profile.dart';
import 'package:splitpass/core/targets.dart';
import 'package:splitpass/engines/diagnostics.dart';

final roblox = Target(
    id: 'roblox', name: 'Roblox', processes: ['r.exe'], domains: ['roblox.com']);
final game = Target(id: 'g', name: 'Game', processes: ['game.exe']);

void main() {
  Diagnostics make({
    Map<String, Object> pages = const {},
    String trace = 'loc=NL\nwarp=on\n',
    bool resolve = true,
    bool everyday = true,
  }) =>
      Diagnostics(
        timeout: const Duration(milliseconds: 50),
        lookup: (host) async =>
            resolve ? [InternetAddress('1.2.3.4')] : <InternetAddress>[],
        get: (url, timeout) async {
          if (url.path == '/cdn-cgi/trace') return (200, trace);
          if (url == everydayUrl) {
            if (!everyday) throw TimeoutException('down');
            return (200, 'ok');
          }
          final page = pages[url.host];
          if (page is int) return (page, '');
          if (page is Exception) throw page;
          throw TimeoutException('slow');
        },
      );

  test('a site that answers passes', () async {
    final results = await make(pages: {'roblox.com': 200})
        .run(targets: [roblox], mode: Mode.light, connected: true);
    expect(results.map((r) => r.title),
        ['Everyday sites work', 'roblox.com opens']);
  });

  test('blocked sites fail with a plain reason', () async {
    final slow = await make()
        .run(targets: [roblox], mode: Mode.light, connected: true);
    expect(slow.last.status, CheckStatus.fail);
    expect(slow.last.detail, contains('Try full mode'));

    final cut = await make(
            pages: {'roblox.com': const SocketException('reset')})
        .run(targets: [roblox], mode: Mode.light, connected: true);
    expect(cut.last.title, "roblox.com doesn't open");

    final noName = await make(resolve: false)
        .run(targets: [roblox], mode: Mode.light, connected: true);
    expect(noName.last.title, "Can't find roblox.com");
  });

  test('full mode checks WARP and warns about the home country', () async {
    final d = make(pages: {'roblox.com': 200}, trace: 'loc=NL\nwarp=on\n');
    var results =
        await d.run(targets: [roblox], mode: Mode.full, connected: true);
    expect(results.last.title, 'Going through WARP');
    expect(results.last.detail, contains('NL'));

    // Home learned while not connected says NL too: hint appears.
    await d.learnHome();
    results = await d.run(targets: [roblox], mode: Mode.full, connected: true);
    expect(results.last.status, CheckStatus.warn);
    expect(results.last.title, 'WARP exits in your own country');
  });

  test('a home answer that arrives after connecting is dropped', () async {
    final d = make(trace: 'loc=NL\nwarp=off\n');
    await d.learnHome(stillPlain: () => false);
    expect(d.homeLocation, isNull);
    await d.learnHome(stillPlain: () => true);
    expect(d.homeLocation, 'NL');
  });

  test('warp=off while connected is a problem', () async {
    final results = await make(pages: {'roblox.com': 200}, trace: 'warp=off')
        .run(targets: [roblox], mode: Mode.full, connected: true);
    expect(results.last.title, 'Not going through WARP');
    expect(results.last.status, CheckStatus.fail);
  });

  test('a connection that breaks everyday sites fails the check', () async {
    final results = await make(pages: {'roblox.com': 200}, everyday: false)
        .run(targets: [roblox], mode: Mode.full, connected: true);
    expect(results.first.title, "Everyday sites don't open");
    expect(results.first.status, CheckStatus.fail);
  });

  test('programs only, not connected: says what it can and cannot test',
      () async {
    final results =
        await make().run(targets: [game], mode: Mode.full, connected: false);
    expect(results.map((r) => r.title),
        ['No websites to test', 'WARP not tested']);
  });
}
