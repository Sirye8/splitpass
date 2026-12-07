import 'dart:io';

import 'package:dynamic_color/dynamic_color.dart';
import 'package:flutter/material.dart';
import 'package:window_manager/window_manager.dart';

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
        title: 'SplitPass',
      ),
      () async {
        await windowManager.setResizable(false);
        await windowManager.setMaximizable(false);
        await windowManager.show();
        await windowManager.focus();
      },
    );
  }
  runApp(const SplitPassApp());
}

class SplitPassApp extends StatelessWidget {
  const SplitPassApp({super.key});

  static ThemeData _theme(ColorScheme? dynamic, Brightness brightness) {
    final scheme = dynamic?.harmonized() ??
        ColorScheme.fromSeed(seedColor: _seed, brightness: brightness);
    return ThemeData(useMaterial3: true, colorScheme: scheme);
  }

  @override
  Widget build(BuildContext context) {
    return DynamicColorBuilder(
      builder: (light, dark) => MaterialApp(
        title: 'SplitPass',
        debugShowCheckedModeBanner: false,
        theme: _theme(light, Brightness.light),
        darkTheme: _theme(dark, Brightness.dark),
        home: const HomeScreen(),
      ),
    );
  }
}

/// Placeholder until the real home screen lands (plan Step 7).
class HomeScreen extends StatelessWidget {
  const HomeScreen({super.key});

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    return Scaffold(
      body: Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Text('SplitPass', style: text.headlineMedium),
            const SizedBox(height: 8),
            Text('Blocked apps, unblocked.', style: text.bodyLarge),
          ],
        ),
      ),
    );
  }
}
