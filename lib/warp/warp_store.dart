import 'dart:convert';
import 'dart:io';

import 'package:win32/win32.dart' show WindowsException;

import '../core/paths.dart';
import 'secret_codec.dart';
import 'warp_client.dart';
import 'warp_identity.dart';

/// Runs [action] with GoodbyeDPI switched on, for when the WARP API itself is
/// blocked. Step 8 provides it; without it no retry happens.
typedef ThroughDpi = Future<T> Function<T>(Future<T> Function() action);

/// Keeps the WARP identity in `%APPDATA%\SplitPass\warp.json`, encrypted with
/// DPAPI, and registers a new one only when there is none.
class WarpStore {
  WarpStore({File? file, SecretCodec? codec})
      : file = file ?? File('${appDataDir()}${Platform.pathSeparator}warp.json'),
        _codec = codec ?? const DpapiCodec();

  final File file;
  final SecretCodec _codec;

  /// The saved identity, or null when there is none or it can't be read (for
  /// example after copying the file from another PC). An unreadable file is
  /// moved aside as `warp.json.bad` so a new registration can replace it.
  Future<WarpIdentity?> load() async {
    if (!await file.exists()) return null;
    try {
      final sealed = base64Decode((await file.readAsString()).trim());
      final plain = _codec.unprotect(sealed);
      final json = jsonDecode(utf8.decode(plain));
      plain.fillRange(0, plain.length, 0);
      if (json is Map<String, dynamic>) return WarpIdentity.fromJson(json);
    } on FormatException {
      // Falls through to the backup below.
    } on WindowsException {
      // DPAPI refused: the file came from another user or PC.
    }
    await file.rename('${file.path}.bad');
    return null;
  }

  /// Encrypts and writes the identity, replacing the old file in one step.
  Future<void> save(WarpIdentity identity) async {
    final plain = utf8.encode(jsonEncode(identity.toJson()));
    final sealed = _codec.protect(plain);
    plain.fillRange(0, plain.length, 0);
    await file.parent.create(recursive: true);
    final temp = File('${file.path}.tmp');
    await temp.writeAsString(base64Encode(sealed), flush: true);
    await temp.rename(file.path);
  }

  Future<WarpIdentity>? _pending;

  /// Returns the saved identity, or registers, saves and returns a new one.
  /// When the API can't be reached and [throughDpi] is given, tries once more
  /// with GoodbyeDPI running.
  ///
  /// Calls that overlap share one attempt, so two quick presses of Connect
  /// can't register two devices and overwrite each other's file.
  Future<WarpIdentity> obtain(WarpClient client, {ThroughDpi? throughDpi}) =>
      _pending ??= _obtain(client, throughDpi)
          .whenComplete(() => _pending = null);

  Future<WarpIdentity> _obtain(WarpClient client, ThroughDpi? throughDpi) async {
    final saved = await load();
    if (saved != null) return saved;
    WarpIdentity identity;
    try {
      identity = await client.register();
    } on WarpUnreachable {
      if (throughDpi == null) rethrow;
      identity = await throughDpi(client.register);
    }
    await save(identity);
    return identity;
  }
}
