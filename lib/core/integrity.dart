import 'dart:convert';
import 'dart:io';
import 'dart:isolate';

import 'package:cryptography/dart.dart';

/// Where the engine pins live: the same file `tools/fetch_engines.ps1`
/// downloads from, bundled as an asset.
const engineManifestAsset = 'tools/engines.json';

/// Returns the SHA-256 of [path] as lowercase hex.
typedef FileHasher = Future<String> Function(String path);

Future<String> _hashFile(String path) => Isolate.run(() {
      final bytes = File(path).readAsBytesSync();
      final digest = const DartSha256().hashSync(bytes).bytes;
      return digest.map((b) => b.toRadixString(16).padLeft(2, '0')).join();
    });

/// Checks the engine files next to the app against their pinned hashes
/// before anything runs as administrator.
///
/// This catches damaged or partial downloads and files swapped after the
/// download, before they run elevated. Every start hashes again: a cache
/// keyed on size and modification time could be fooled, since both can be
/// set by anything that can write the file.
///
/// It can't help when the whole folder is untrusted: whoever can replace an
/// engine can also replace `splitpass.exe`. Keep the app in a folder only
/// you (or administrators) can change.
class EngineIntegrity {
  EngineIntegrity({
    required Map<String, String> pins,
    required this.enginesRoot,
    FileHasher? hasher,
  })  : _pins = Map.unmodifiable(pins),
        _hash = hasher ?? _hashFile;

  /// Reads the pins out of `engines.json`: each file's `to` path (such as
  /// `sing-box/sing-box.exe`) and its `sha256`.
  factory EngineIntegrity.fromManifest(
    String manifestJson, {
    required String enginesRoot,
    FileHasher? hasher,
  }) {
    final pins = <String, String>{};
    final json = jsonDecode(manifestJson) as Map<String, dynamic>;
    for (final engine in json['engines'] as List) {
      for (final file in (engine as Map<String, dynamic>)['files'] as List) {
        final entry = file as Map<String, dynamic>;
        pins[entry['to'] as String] = (entry['sha256'] as String).toLowerCase();
      }
    }
    return EngineIntegrity(pins: pins, enginesRoot: enginesRoot, hasher: hasher);
  }

  /// The `engines` folder next to the app.
  final String enginesRoot;
  final Map<String, String> _pins;
  final FileHasher _hash;

  /// The pinned files of one engine, such as `goodbyedpi`.
  List<String> filesOf(String engine) =>
      _pins.keys.where((p) => p.startsWith('$engine/')).toList()..sort();

  /// Returns a plain sentence describing the first problem with [engine]'s
  /// files, or null when every file is present and matches its pin.
  Future<String?> check(String engine) async {
    final files = filesOf(engine);
    if (files.isEmpty) return 'No pinned files are known for $engine.';
    for (final relative in files) {
      final path = '$enginesRoot${Platform.pathSeparator}'
          '${relative.replaceAll('/', Platform.pathSeparator)}';
      final file = File(path);
      if (!await file.exists()) {
        return '$engine is missing from the app folder ($relative). Download '
            'SplitPass again and unzip the whole folder.';
      }
      if (await _hash(path) != _pins[relative]) {
        return '$relative in the app folder has been changed or damaged, so '
            'SplitPass will not run it. Download SplitPass again from the '
            'official release page.';
      }
    }
    return null;
  }
}
