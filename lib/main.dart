import 'dart:async';
import 'dart:io';

import 'package:dynamic_color/dynamic_color.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:window_manager/window_manager.dart';

import 'core/autostart.dart';
import 'core/integrity.dart';
import 'core/paths.dart';
import 'core/settings_store.dart';
import 'core/targets.dart';
import 'engines/conflicts.dart';
import 'engines/diagnostics.dart';
import 'engines/dpi/goodbyedpi_engine.dart';
import 'engines/mode_engine.dart';
import 'engines/tunnel/singbox_engine.dart';
import 'engines/warp_setup.dart';
import 'ui/app_model.dart';
import 'ui/shell.dart';
import 'ui/strings.dart';
import 'ui/theme.dart';
import 'ui/tray.dart';
import 'warp/warp_client.dart';
import 'warp/warp_store.dart';

/// Shown under Settings → About.
const appVersion = '0.1';

Future<void> main(List<String> args) async {
  WidgetsFlutterBinding.ensureInitialized();
  // The start-up task starts the app hidden in the tray.
  final hidden = args.contains(Autostart.trayArgument);
  if (Platform.isWindows) {
    await windowManager.ensureInitialized();
    const size = Size(420, 640);
    await windowManager.waitUntilReadyToShow(
      const WindowOptions(
        size: size,
        minimumSize: size,
        maximumSize: size,
        center: true,
        title: S.appName,
        titleBarStyle: TitleBarStyle.hidden,
      ),
      () async {
        await windowManager.setResizable(false);
        await windowManager.setMaximizable(false);
        if (!hidden) {
          await windowManager.show();
          await windowManager.focus();
        }
      },
    );
  }

  final store = SettingsStore();
  final integrity = EngineIntegrity.fromManifest(
    await rootBundle.loadString(engineManifestAsset),
    enginesRoot: enginesRoot(),
  );

  late final AppModel model;
  final light = GoodbyeDpiEngine();
  final warpStore = WarpStore();
  final warpClient = WarpClient();
  final full = SingBoxEngine(
    // Registers WARP on first use; if the provider blocks the WARP API,
    // GoodbyeDPI helps for the length of the registration.
    identity: () => warpStore.obtain(
      warpClient,
      throughDpi: warpThroughDpi(
        light,
        strategy: () => model.settings.strategy,
        checkFiles: integrity.check,
      ),
    ),
    onEndpoint: (endpoint) => model.rememberEndpoint(endpoint),
  );
  final engine = ModeEngine(
    light: light,
    full: full,
    checkFiles: integrity.check,
    findConflicts: otherTunnels,
  );
  model = AppModel(
    engine: engine,
    presets: await loadPresets(rootBundle),
    settings: await store.load(),
    store: store,
    diagnostics: Diagnostics(),
    autostart: Platform.isWindows ? Autostart() : null,
  );

  if (Platform.isWindows) await AppTray(model).init();
  runApp(SplitPassApp(model: model));

  unawaited(model.refreshAutostart());
  if (model.settings.connectOnStart) unawaited(model.toggleConnection());
}

class SplitPassApp extends StatelessWidget {
  const SplitPassApp({super.key, required this.model});

  final AppModel model;

  /// The theme for [brightness]; see [buildTheme].
  static ThemeData theme(
    ColorScheme? system,
    Brightness brightness, {
    Color? accent,
    bool pureBlack = false,
  }) =>
      buildTheme(
        brightness: brightness,
        system: system,
        accent: accent,
        pureBlack: pureBlack,
      );

  @override
  Widget build(BuildContext context) {
    return DynamicColorBuilder(
      builder: (light, dark) => ListenableBuilder(
        listenable: model,
        builder: (context, _) => MaterialApp(
          title: S.appName,
          debugShowCheckedModeBanner: false,
          themeMode: model.settings.theme,
          theme: theme(light, Brightness.light,
              accent: model.settings.accent),
          darkTheme: theme(dark, Brightness.dark,
              accent: model.settings.accent,
              pureBlack: model.settings.pureBlack),
          home: Shell(
            model: model,
            version: appVersion,
            onMinimize: Platform.isWindows ? windowManager.minimize : null,
            onClose: Platform.isWindows ? windowManager.close : null,
          ),
        ),
      ),
    );
  }
}
