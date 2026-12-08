import 'dart:async';
import 'dart:io';

import 'package:dynamic_color/dynamic_color.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:window_manager/window_manager.dart';

import 'core/integrity.dart';
import 'core/paths.dart';
import 'core/settings_store.dart';
import 'core/targets.dart';
import 'engines/conflicts.dart';
import 'engines/diagnostics.dart';
import 'engines/dpi/goodbyedpi_engine.dart';
import 'engines/engine.dart';
import 'engines/mode_engine.dart';
import 'engines/tunnel/singbox_engine.dart';
import 'engines/warp_setup.dart';
import 'ui/app_model.dart';
import 'ui/shell.dart';
import 'ui/strings.dart';
import 'warp/warp_client.dart';
import 'warp/warp_store.dart';

/// Shown under Settings → About.
const appVersion = '0.1';

/// Fallback seed when Windows doesn't report an accent color.
const _seed = Color(0xFF3F6CDB);

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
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
        await windowManager.show();
        await windowManager.focus();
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
  );

  if (Platform.isWindows) {
    // Every way of closing (the X, Alt+F4, the taskbar) stops the engine
    // first, so the tunnel adapter and the WinDivert driver go away cleanly.
    await windowManager.setPreventClose(true);
    windowManager.addListener(_StopOnClose(engine));
  }
  runApp(SplitPassApp(model: model));
}

class _StopOnClose with WindowListener {
  _StopOnClose(this.engine);

  final EngineController engine;
  bool _closing = false;

  @override
  Future<void> onWindowClose() async {
    if (_closing) return;
    _closing = true;
    try {
      await windowManager.hide();
      await engine.stop().timeout(const Duration(seconds: 10));
    } catch (_) {
      // A slow or failing stop must not keep the app alive; the Job Object
      // takes the engines down with it.
    } finally {
      await windowManager.destroy();
    }
  }
}

class SplitPassApp extends StatelessWidget {
  const SplitPassApp({super.key, required this.model});

  final AppModel model;

  static ThemeData theme(ColorScheme? dynamic, Brightness brightness) {
    final scheme = dynamic?.harmonized() ??
        ColorScheme.fromSeed(seedColor: _seed, brightness: brightness);
    return ThemeData(
      useMaterial3: true,
      colorScheme: scheme,
      visualDensity: VisualDensity.standard,
      textSelectionTheme: TextSelectionThemeData(
        selectionColor: scheme.primary.withValues(alpha: 0.3),
        cursorColor: scheme.primary,
      ),
      scrollbarTheme: ScrollbarThemeData(
        thumbColor: WidgetStatePropertyAll(scheme.outlineVariant),
        radius: const Radius.circular(8),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return DynamicColorBuilder(
      builder: (light, dark) => ListenableBuilder(
        listenable: model,
        builder: (context, _) => MaterialApp(
          title: S.appName,
          debugShowCheckedModeBanner: false,
          themeMode: model.settings.theme,
          theme: theme(light, Brightness.light),
          darkTheme: theme(dark, Brightness.dark),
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
