import 'dart:convert';
import 'dart:ffi';
import 'dart:io';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';
import 'package:win32/win32.dart';

/// Encrypts data at rest.
abstract class SecretCodec {
  Uint8List protect(List<int> plain);
  Uint8List unprotect(List<int> sealed);
}

/// Windows DPAPI (`CryptProtectData`) for the current user: only this user
/// on this PC can decrypt the data, and no password is needed. Copying the
/// file to another PC or account makes it unreadable, which is what we want
/// for a WARP token and private key.
class DpapiCodec implements SecretCodec {
  const DpapiCodec();

  /// Extra input mixed into the encryption, so other programs running as the
  /// same user can't decrypt our file by calling DPAPI blindly.
  static final _entropy = utf8.encode('SplitPass WARP identity v1');

  /// No UI may be shown; fail instead.
  static const _uiForbidden = 0x1;

  @override
  Uint8List protect(List<int> plain) => _call(plain, encrypt: true);

  @override
  Uint8List unprotect(List<int> sealed) => _call(sealed, encrypt: false);

  Uint8List _call(List<int> data, {required bool encrypt}) {
    if (!Platform.isWindows) {
      throw UnsupportedError('DPAPI is only available on Windows');
    }
    final input = _blob(data);
    final entropy = _blob(_entropy);
    final output = calloc<CRYPT_INTEGER_BLOB>();
    try {
      final ok = encrypt
          ? CryptProtectData(input, nullptr, entropy, nullptr, nullptr,
              _uiForbidden, output)
          : CryptUnprotectData(input, nullptr, entropy, nullptr, nullptr,
              _uiForbidden, output);
      if (ok == FALSE) {
        throw WindowsException(HRESULT_FROM_WIN32(GetLastError()));
      }
      final result = Uint8List.fromList(
          output.ref.pbData.asTypedList(output.ref.cbData));
      // Wipe the plaintext copy Windows handed back before freeing it.
      if (!encrypt) output.ref.pbData.asTypedList(output.ref.cbData).fillRange(0, output.ref.cbData, 0);
      LocalFree(output.ref.pbData);
      return result;
    } finally {
      _free(input, wipe: encrypt);
      _free(entropy);
      calloc.free(output);
    }
  }

  static Pointer<CRYPT_INTEGER_BLOB> _blob(List<int> data) {
    final blob = calloc<CRYPT_INTEGER_BLOB>();
    final bytes = calloc<Uint8>(data.isEmpty ? 1 : data.length);
    bytes.asTypedList(data.length).setAll(0, data);
    blob.ref
      ..cbData = data.length
      ..pbData = bytes;
    return blob;
  }

  static void _free(Pointer<CRYPT_INTEGER_BLOB> blob, {bool wipe = false}) {
    if (wipe) {
      blob.ref.pbData.asTypedList(blob.ref.cbData).fillRange(0, blob.ref.cbData, 0);
    }
    calloc.free(blob.ref.pbData);
    calloc.free(blob);
  }
}
