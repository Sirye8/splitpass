import 'package:dynamic_color/dynamic_color.dart';
import 'package:flutter/material.dart';

/// Used when Windows reports no accent colour and none is picked.
const defaultSeed = Color(0xFF3F6CDB);

/// A ready-made accent colour on the Appearance settings.
class AccentPreset {
  const AccentPreset(this.name, this.color);

  final String name;
  final Color color;
}

/// The ready-made accents. Each one is a seed: Material builds the whole
/// palette (containers, tints, dark variants) from it, so every one of them
/// keeps the app's contrast in light, dark and pure black.
const accentPresets = [
  AccentPreset('Blue', defaultSeed),
  AccentPreset('Teal', Color(0xFF00897B)),
  AccentPreset('Green', Color(0xFF388E3C)),
  AccentPreset('Amber', Color(0xFFFFA000)),
  AccentPreset('Orange', Color(0xFFEF6C00)),
  AccentPreset('Red', Color(0xFFD32F2F)),
  AccentPreset('Pink', Color(0xFFD81B60)),
  AccentPreset('Purple', Color(0xFF7E57C2)),
];

/// The preset with exactly this colour, or null for a custom colour.
AccentPreset? presetFor(Color? color) {
  if (color == null) return null;
  for (final preset in accentPresets) {
    if (preset.color.toARGB32() == color.toARGB32()) return preset;
  }
  return null;
}

/// Builds the app's theme.
///
/// - [accent] wins when set. Otherwise [system] (the Windows accent, from
///   dynamic_color) is used, and [defaultSeed] when Windows has none.
/// - [pureBlack] only affects dark themes: surfaces become true black, and
///   the raised ones (cards, the navigation bar) a near-black tinted with the
///   accent, so layers stay visible without grey.
ThemeData buildTheme({
  required Brightness brightness,
  ColorScheme? system,
  Color? accent,
  bool pureBlack = false,
}) {
  var scheme = accent != null
      ? ColorScheme.fromSeed(seedColor: accent, brightness: brightness)
      : system?.harmonized() ??
            ColorScheme.fromSeed(
              seedColor: defaultSeed,
              brightness: brightness,
            );
  if (pureBlack && brightness == Brightness.dark) scheme = blackScheme(scheme);

  return ThemeData(
    useMaterial3: true,
    colorScheme: scheme,
    visualDensity: VisualDensity.standard,
    scaffoldBackgroundColor: scheme.surface,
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

/// [scheme] with true black surfaces and accent-tinted near-black layers.
ColorScheme blackScheme(ColorScheme scheme) {
  Color layer(double amount) =>
      Color.alphaBlend(scheme.primary.withValues(alpha: amount), Colors.black);
  return scheme.copyWith(
    surface: Colors.black,
    surfaceDim: Colors.black,
    surfaceContainerLowest: Colors.black,
    surfaceContainerLow: layer(0.05),
    surfaceContainer: layer(0.08),
    surfaceContainerHigh: layer(0.11),
    surfaceContainerHighest: layer(0.15),
    surfaceBright: layer(0.18),
  );
}
