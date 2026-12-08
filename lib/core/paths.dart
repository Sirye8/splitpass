import 'dart:io';

/// The app's data folder: `%APPDATA%\SplitPass`. Settings, the WARP identity
/// and the generated engine configs live here.
String appDataDir() {
  final base = Platform.environment['APPDATA'] ??
      Platform.environment['HOME'] ??
      Directory.systemTemp.path;
  return '$base${Platform.pathSeparator}SplitPass';
}

/// The `engines` folder next to the app.
String enginesRoot() {
  final appDir = File(Platform.resolvedExecutable).parent.path;
  return '$appDir${Platform.pathSeparator}engines';
}

/// The folder holding one engine's files, `engines\<name>` next to the app.
String engineDir(String name) =>
    '${enginesRoot()}${Platform.pathSeparator}$name';
