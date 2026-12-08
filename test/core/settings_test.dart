import 'dart:io';

import 'package:flutter/material.dart' show Color, ThemeMode;
import 'package:flutter_test/flutter_test.dart';
import 'package:splitpass/core/profile.dart';
import 'package:splitpass/core/settings_store.dart';
import 'package:splitpass/core/targets.dart';

void main() {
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
    domains: ['discord.com', 'roblox.com'],
    builtIn: true,
  );
  final custom = Target(
    id: 'c1',
    name: 'My game',
    processes: ['game.exe'],
    domains: [],
  );

  group('Profile', () {
    test('merges targets, drops duplicates and sorts', () {
      final profile = Profile.fromTargets(
        mode: Mode.full,
        targets: [discord, roblox],
      );
      expect(profile.processes, ['discord.exe', 'robloxplayerbeta.exe']);
      expect(profile.domains, ['discord.com', 'roblox.com']);
    });

    test('is empty when the mode has nothing to act on', () {
      final processesOnly = [custom];
      expect(
        Profile.fromTargets(mode: Mode.light, targets: processesOnly).isEmpty,
        isTrue,
      );
      expect(
        Profile.fromTargets(mode: Mode.full, targets: processesOnly).isEmpty,
        isFalse,
      );
    });
  });

  group('Settings', () {
    test('active targets are the enabled presets plus custom ones', () {
      final settings = Settings(
        enabledPresets: ['roblox', 'gone'],
        customTargets: [custom],
      );
      expect(settings.activeTargets([roblox, discord]), [roblox, custom]);
    });

    test('survive a JSON round trip', () {
      final settings = Settings(
        mode: Mode.full,
        strategy: DpiStrategy.mode7,
        enabledPresets: ['discord'],
        customTargets: [custom],
        endpoint: warpEndpoints[2],
        theme: ThemeMode.dark,
        autostart: true,
        accent: const Color(0xFF00897B),
        closeToTray: false,
        connectOnStart: true,
        pureBlack: true,
      );
      final back = Settings.fromJson(settings.toJson());
      expect(back.toJson(), settings.toJson());
    });

    test('fall back to defaults for values they do not understand', () {
      final settings = Settings.fromJson({
        'mode': 'turbo',
        'strategy': 42,
        'enabledPresets': 'roblox',
        'customTargets': [
          {
            'id': 'ok',
            'name': 'Ok',
            'processes': ['ok.exe'],
          },
          {'id': 'empty', 'name': 'Empty'},
          'garbage',
        ],
        'endpoint': 'nope',
        'theme': 'neon',
        'autostart': 'yes',
      });
      expect(settings.mode, Mode.full);
      expect(settings.strategy, DpiStrategy.mode9);
      expect(settings.enabledPresets, isEmpty);
      expect(settings.customTargets.map((t) => t.id), ['ok']);
      expect(settings.endpoint, isNull);
      expect(settings.theme, ThemeMode.system);
      expect(settings.autostart, isFalse);
    });
  });

  group('SettingsStore', () {
    late Directory dir;
    late SettingsStore store;

    setUp(() {
      dir = Directory.systemTemp.createTempSync('splitpass_settings_');
      store = SettingsStore(File('${dir.path}/sub/settings.json'));
    });
    tearDown(() => dir.deleteSync(recursive: true));

    test('returns defaults when there is no file', () async {
      expect((await store.load()).toJson(), Settings().toJson());
    });

    test('saves and loads', () async {
      final settings = Settings(
        mode: Mode.full,
        enabledPresets: ['roblox'],
        autostart: true,
      );
      await store.save(settings);
      expect((await store.load()).toJson(), settings.toJson());
      expect(File('${store.file.path}.tmp').existsSync(), isFalse);
    });

    test('keeps a broken file aside and starts with defaults', () async {
      store.file.parent.createSync(recursive: true);
      store.file.writeAsStringSync('{not json');
      expect((await store.load()).toJson(), Settings().toJson());
      expect(File('${store.file.path}.bad').readAsStringSync(), '{not json');
    });
  });
}
