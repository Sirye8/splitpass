import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:splitpass/core/targets.dart';

void main() {
  group('normalizeProcess', () {
    test('keeps the file name of a path, lowercased', () {
      expect(normalizeProcess(r'C:\Games\Foo\FooGame.EXE'), 'foogame.exe');
      expect(normalizeProcess('/opt/x/bar.exe'), 'bar.exe');
      expect(normalizeProcess('  Discord.exe '), 'discord.exe');
    });

    test('rejects anything that is not an exe name', () {
      expect(normalizeProcess(''), isNull);
      expect(normalizeProcess('.exe'), isNull);
      expect(normalizeProcess('notes.txt'), isNull);
      expect(normalizeProcess('bad|name.exe'), isNull);
    });
  });

  group('normalizeDomain', () {
    test('strips scheme, path, port, wildcard and trailing dot', () {
      expect(normalizeDomain('https://www.Example.com/path?q=1'),
          'www.example.com');
      expect(normalizeDomain('*.example.com'), 'example.com');
      expect(normalizeDomain('.example.com'), 'example.com');
      expect(normalizeDomain('example.com:443'), 'example.com');
      expect(normalizeDomain('example.com.'), 'example.com');
    });

    test('rejects things that are not domains', () {
      expect(normalizeDomain(''), isNull);
      expect(normalizeDomain('localhost'), isNull);
      expect(normalizeDomain('not a domain.com'), isNull);
      expect(normalizeDomain('-bad.com'), isNull);
      expect(normalizeDomain('1.2.3.4'), isNull);
    });
  });

  test('Target drops invalid and duplicate entries', () {
    final target = Target(
      id: 'x',
      name: 'X',
      processes: ['A.exe', 'a.exe', 'nope.txt'],
      domains: ['x.com', 'X.com', 'https://x.com/'],
    );
    expect(target.processes, ['a.exe']);
    expect(target.domains, ['x.com']);
  });

  test('Target survives a JSON round trip', () {
    final target = Target(
        id: 'c1', name: 'Custom', processes: ['a.exe'], domains: ['a.com']);
    expect(Target.fromJson(target.toJson()), target);
  });

  test('parsePreset rejects a preset with nothing in it', () {
    expect(() => parsePreset('{"id": "e", "name": "Empty"}'),
        throwsFormatException);
  });

  test('every preset file in assets/presets parses and is not empty', () {
    final files = Directory('assets/presets')
        .listSync()
        .whereType<File>()
        .where((f) => f.path.endsWith('.json'))
        .toList();
    expect(files, isNotEmpty);
    final ids = <String>{};
    for (final file in files) {
      final preset = parsePreset(file.readAsStringSync());
      expect(preset.builtIn, isTrue);
      expect(file.uri.pathSegments.last, '${preset.id}.json',
          reason: 'a preset file is named after its id');
      expect(ids.add(preset.id), isTrue, reason: 'ids are unique');
    }
  });

  testWidgets('loadPresets finds the bundled presets, sorted by name',
      (tester) async {
    final presets = await loadPresets(rootBundle);
    expect(presets.map((p) => p.id), containsAll(['discord', 'roblox']));
    final names = presets.map((p) => p.name.toLowerCase()).toList();
    expect(names, [...names]..sort());
  });

  test('WarpEndpoint.tryParse', () {
    expect(WarpEndpoint.tryParse('162.159.192.1:2408'),
        const WarpEndpoint('162.159.192.1', 2408));
    expect(WarpEndpoint.tryParse('host'), isNull);
    expect(WarpEndpoint.tryParse('host:0'), isNull);
    expect(WarpEndpoint.tryParse(null), isNull);
    expect(warpEndpoints.first.toString(), 'engage.cloudflareclient.com:2408');
  });
}
