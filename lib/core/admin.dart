import 'dart:ffi';
import 'dart:io';

import 'package:ffi/ffi.dart';
import 'package:win32/win32.dart';

/// Shown when the app runs without admin rights.
const notElevatedMessage =
    'SplitPass needs to run as administrator, because both engines install a '
    'network driver. Close it, then right-click splitpass.exe and choose '
    '"Run as administrator".';

/// True when this process has admin rights (an elevated token).
///
/// The manifest asks for admin rights, so this is normally true. It can be
/// false under `flutter run` from a normal terminal, or if the manifest was
/// changed. Always false off Windows.
bool isElevated() {
  if (!Platform.isWindows) return false;
  final token = calloc<HANDLE>();
  final elevation = calloc<Uint32>();
  final returned = calloc<Uint32>();
  try {
    if (OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, token) == FALSE) {
      return false;
    }
    try {
      final ok = GetTokenInformation(
        token.value,
        TokenElevation,
        elevation,
        sizeOf<Uint32>(),
        returned,
      );
      return ok != FALSE && elevation.value != 0;
    } finally {
      CloseHandle(token.value);
    }
  } finally {
    calloc.free(token);
    calloc.free(elevation);
    calloc.free(returned);
  }
}
