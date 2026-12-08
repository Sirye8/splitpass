import 'dart:io';

import 'package:dynamic_color/dynamic_color.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:window_manager/window_manager.dart';

import 'core/settings_store.dart';
import 'core/targets.dart';
import 'engines/engine.dart';
import 'ui/app_model.dart';
import 'ui/shell.dart';
import 'ui/strings.dart';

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
  final model = AppModel(
    // The real engines replace this in plan Step 8.
    engine: FakeEngineController(),
    presets: await loadPresets(rootBundle),
    settings: await store.load(),
    store: store,
  );
  runApp(SplitPassApp(model: model));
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
