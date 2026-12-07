import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart' show ThemeMode;

import 'paths.dart';
import 'profile.dart';
import 'targets.dart';

/// The user's choices, saved as JSON in `%APPDATA%\SplitPass\settings.json`.
class Settings {
  Settings({
    this.mode = Mode.light,
    this.strategy = DpiStrategy.mode9,
    Iterable<String> enabledPresets = const [],
    Iterable<Target> customTargets = const [],
    this.endpoint,
    this.theme = ThemeMode.system,
    this.autostart = false,
  })  : enabledPresets = Set.unmodifiable(enabledPresets),
        customTargets = List.unmodifiable(customTargets);

  final Mode mode;
  final DpiStrategy strategy;

  /// Ids of the built-in presets the user switched on.
  final Set<String> enabledPresets;

  /// Targets the user made. These are always on while they exist.
  final List<Target> customTargets;

  /// The last WARP endpoint that passed the health check.
  final WarpEndpoint? endpoint;
  final ThemeMode theme;
  final bool autostart;

  /// The targets that apply right now: the enabled presets plus every custom
  /// target. Preset ids that no longer exist are skipped.
  List<Target> activeTargets(List<Target> presets) => [
        ...presets.where((p) => enabledPresets.contains(p.id)),
        ...customTargets,
      ];

  /// The profile an engine gets for these settings.
  Profile profile(List<Target> presets) => Profile.fromTargets(
        mode: mode,
        strategy: strategy,
        targets: activeTargets(presets),
        endpoint: endpoint,
      );

  Settings copyWith({
    Mode? mode,
    DpiStrategy? strategy,
    Iterable<String>? enabledPresets,
    Iterable<Target>? customTargets,
    WarpEndpoint? endpoint,
    bool clearEndpoint = false,
    ThemeMode? theme,
    bool? autostart,
  }) {
    return Settings(
      mode: mode ?? this.mode,
      strategy: strategy ?? this.strategy,
      enabledPresets: enabledPresets ?? this.enabledPresets,
      customTargets: customTargets ?? this.customTargets,
      endpoint: clearEndpoint ? null : (endpoint ?? this.endpoint),
      theme: theme ?? this.theme,
      autostart: autostart ?? this.autostart,
    );
  }

  Map<String, dynamic> toJson() => {
        'version': 1,
        'mode': mode.name,
        'strategy': strategy.name,
        'enabledPresets': enabledPresets.toList()..sort(),
        'customTargets': [for (final t in customTargets) t.toJson()],
        'endpoint': endpoint?.toString(),
        'theme': theme.name,
        'autostart': autostart,
      };

  /// Reads settings, falling back to the default for any value that is
  /// missing or not understood, so a hand-edited or older file never stops
  /// the app from starting.
  factory Settings.fromJson(Map<String, dynamic> json) {
    final defaults = Settings();
    return Settings(
      mode: _enumByName(Mode.values, json['mode']) ?? defaults.mode,
      strategy:
          _enumByName(DpiStrategy.values, json['strategy']) ?? defaults.strategy,
      enabledPresets: json['enabledPresets'] is List
          ? (json['enabledPresets'] as List).whereType<String>()
          : defaults.enabledPresets,
      customTargets: _customTargets(json['customTargets']),
      endpoint: WarpEndpoint.tryParse(json['endpoint'] as String?),
      theme: _enumByName(ThemeMode.values, json['theme']) ?? defaults.theme,
      autostart: json['autostart'] is bool
          ? json['autostart'] as bool
          : defaults.autostart,
    );
  }

  static List<Target> _customTargets(Object? value) {
    if (value is! List) return const [];
    final targets = <Target>[];
    for (final entry in value) {
      if (entry is! Map<String, dynamic>) continue;
      if (entry['id'] is! String || entry['name'] is! String) continue;
      final target = Target.fromJson(entry);
      if (!target.isEmpty) targets.add(target);
    }
    return targets;
  }
}

T? _enumByName<T extends Enum>(List<T> values, Object? name) {
  for (final value in values) {
    if (value.name == name) return value;
  }
  return null;
}

/// Loads and saves [Settings] in one JSON file.
class SettingsStore {
  SettingsStore([File? file])
      : file = file ?? File('${appDataDir()}${Platform.pathSeparator}settings.json');

  final File file;

  /// Returns the saved settings, or the defaults when the file is missing or
  /// unreadable. A broken file is kept as `settings.json.bad` for support.
  Future<Settings> load() async {
    if (!await file.exists()) return Settings();
    try {
      final json = jsonDecode(await file.readAsString());
      if (json is Map<String, dynamic>) return Settings.fromJson(json);
    } on FormatException {
      // Falls through to the backup below.
    }
    await file.copy('${file.path}.bad');
    return Settings();
  }

  /// Writes to a temp file first and then renames it over the old one, so a
  /// crash mid-write never leaves a half-written settings file.
  Future<void> save(Settings settings) async {
    await file.parent.create(recursive: true);
    final temp = File('${file.path}.tmp');
    await temp.writeAsString(
      const JsonEncoder.withIndent('  ').convert(settings.toJson()),
      flush: true,
    );
    await temp.rename(file.path);
  }
}
