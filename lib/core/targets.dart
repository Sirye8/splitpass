import 'dart:convert';

import 'package:flutter/services.dart';

/// A named set of apps and sites to unblock, such as "Roblox" or "Discord".
///
/// Light mode uses only [domains]. Full mode tunnels both the [processes]
/// (matched by file name) and the [domains] (matched by suffix).
class Target {
  Target({
    required this.id,
    required this.name,
    Iterable<String> processes = const [],
    Iterable<String> domains = const [],
    this.builtIn = false,
  })  : processes = List.unmodifiable(_normalizeAll(processes, normalizeProcess)),
        domains = List.unmodifiable(_normalizeAll(domains, normalizeDomain));

  /// Stable id. Presets use their file name; custom targets get a generated one.
  final String id;
  final String name;
  final List<String> processes;
  final List<String> domains;

  /// True for presets shipped with the app. Those can be switched on and off
  /// but not edited.
  final bool builtIn;

  bool get isEmpty => processes.isEmpty && domains.isEmpty;

  factory Target.fromJson(Map<String, dynamic> json, {bool builtIn = false}) {
    return Target(
      id: json['id'] as String,
      name: json['name'] as String,
      processes: _stringList(json['processes']),
      domains: _stringList(json['domains']),
      builtIn: builtIn,
    );
  }

  Map<String, dynamic> toJson() => {
        'id': id,
        'name': name,
        'processes': processes,
        'domains': domains,
      };

  Target copyWith({
    String? name,
    Iterable<String>? processes,
    Iterable<String>? domains,
  }) {
    return Target(
      id: id,
      name: name ?? this.name,
      processes: processes ?? this.processes,
      domains: domains ?? this.domains,
      builtIn: builtIn,
    );
  }

  @override
  bool operator ==(Object other) =>
      other is Target &&
      other.id == id &&
      other.name == name &&
      other.builtIn == builtIn &&
      _listEquals(other.processes, processes) &&
      _listEquals(other.domains, domains);

  @override
  int get hashCode => Object.hash(
      id, name, builtIn, Object.hashAll(processes), Object.hashAll(domains));

  @override
  String toString() => 'Target($id)';
}

/// Where the built-in presets live. Each preset is one JSON file there.
const presetAssetDir = 'assets/presets/';

/// Loads every built-in preset, sorted by name.
Future<List<Target>> loadPresets(AssetBundle bundle) async {
  final manifest = await AssetManifest.loadFromAssetBundle(bundle);
  final paths = manifest
      .listAssets()
      .where((p) => p.startsWith(presetAssetDir) && p.endsWith('.json'));
  final presets = <Target>[];
  for (final path in paths) {
    presets.add(parsePreset(await bundle.loadString(path)));
  }
  presets.sort((a, b) => a.name.toLowerCase().compareTo(b.name.toLowerCase()));
  return presets;
}

/// Parses one preset file.
Target parsePreset(String source) {
  final json = jsonDecode(source) as Map<String, dynamic>;
  final target = Target.fromJson(json, builtIn: true);
  if (target.isEmpty) {
    throw FormatException('Preset "${target.id}" lists no processes or domains');
  }
  return target;
}

/// Turns user input into a process name sing-box can match, or null if it
/// isn't one. Accepts a full path (from the file picker) and keeps only the
/// file name, lowercased, because Windows file names are case-insensitive.
String? normalizeProcess(String input) {
  var name = input.trim();
  final slash = name.lastIndexOf(RegExp(r'[\\/]'));
  if (slash >= 0) name = name.substring(slash + 1);
  name = name.toLowerCase();
  if (!name.endsWith('.exe') || name.length <= 4) return null;
  if (name.contains(RegExp(r'[<>:"|?*\x00-\x1f]'))) return null;
  return name;
}

/// Turns user input such as `https://www.Example.com/path` or `*.example.com`
/// into a bare domain suffix (`www.example.com`, `example.com`), or null if it
/// isn't a valid domain.
String? normalizeDomain(String input) {
  var domain = input.trim().toLowerCase();
  domain = domain.replaceFirst(RegExp(r'^[a-z][a-z0-9+.-]*://'), '');
  domain = domain.split(RegExp(r'[/?#]')).first;
  domain = domain.replaceFirst(RegExp(r':\d+$'), '');
  domain = domain.replaceFirst(RegExp(r'^\*?\.'), '');
  if (domain.endsWith('.')) domain = domain.substring(0, domain.length - 1);
  if (!_domainPattern.hasMatch(domain)) return null;
  return domain;
}

final _domainPattern = RegExp(
  r'^(?=.{1,253}$)([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z][a-z0-9-]{0,61}[a-z0-9]$',
);

/// A Cloudflare WARP WireGuard endpoint.
class WarpEndpoint {
  const WarpEndpoint(this.host, this.port);

  final String host;
  final int port;

  /// Parses `host:port`. Returns null for anything else.
  static WarpEndpoint? tryParse(String? value) {
    if (value == null) return null;
    final colon = value.lastIndexOf(':');
    if (colon <= 0) return null;
    final port = int.tryParse(value.substring(colon + 1));
    if (port == null || port < 1 || port > 65535) return null;
    return WarpEndpoint(value.substring(0, colon), port);
  }

  @override
  bool operator ==(Object other) =>
      other is WarpEndpoint && other.host == host && other.port == port;

  @override
  int get hashCode => Object.hash(host, port);

  @override
  String toString() => '$host:$port';
}

/// WARP endpoints to try in order. The first that passes the health check is
/// remembered in the settings.
const warpEndpoints = [
  WarpEndpoint('engage.cloudflareclient.com', 2408),
  WarpEndpoint('162.159.192.1', 2408),
  WarpEndpoint('162.159.192.1', 500),
  WarpEndpoint('162.159.192.1', 1701),
  WarpEndpoint('162.159.192.1', 4500),
  WarpEndpoint('162.159.192.1', 854),
];

List<String> _stringList(Object? value) =>
    value is List ? value.whereType<String>().toList() : const [];

/// Normalizes, drops invalid entries and duplicates, keeps the first order.
List<String> _normalizeAll(
    Iterable<String> values, String? Function(String) normalize) {
  final seen = <String>{};
  final result = <String>[];
  for (final value in values) {
    final normalized = normalize(value);
    if (normalized != null && seen.add(normalized)) result.add(normalized);
  }
  return result;
}

bool _listEquals(List<String> a, List<String> b) {
  if (a.length != b.length) return false;
  for (var i = 0; i < a.length; i++) {
    if (a[i] != b[i]) return false;
  }
  return true;
}
