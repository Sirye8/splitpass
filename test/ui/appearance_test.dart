import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:splitpass/core/settings_store.dart';
import 'package:splitpass/engines/engine.dart';
import 'package:splitpass/main.dart';
import 'package:splitpass/ui/app_model.dart';
import 'package:splitpass/ui/settings/color_picker.dart';
import 'package:splitpass/ui/settings/settings_page.dart';
import 'package:splitpass/ui/strings.dart';
import 'package:splitpass/ui/theme.dart';

void main() {
  group('hex colours', () {
    test('round trip and reject junk', () {
      const teal = Color(0xFF00897B);
      expect(colorToHex(teal), '#00897B');
      expect(colorFromHex('#00897b')?.toARGB32(), teal.toARGB32());
      expect(colorFromHex('00897B')?.toARGB32(), teal.toARGB32());
      for (final junk in [null, 42, '', '#123', '#GGGGGG', '#00897B00']) {
        expect(colorFromHex(junk), isNull, reason: '$junk');
      }
    });
  });

  group('buildTheme', () {
    test('pure black only changes the dark theme', () {
      final black = buildTheme(brightness: Brightness.dark, pureBlack: true);
      expect(black.colorScheme.surface.toARGB32(), Colors.black.toARGB32());
      expect(black.scaffoldBackgroundColor.toARGB32(), Colors.black.toARGB32());
      // Raised layers stay a little lighter, so cards still read as cards.
      expect(
        black.colorScheme.surfaceContainerHigh,
        isNot(equals(Colors.black)),
      );

      final light = buildTheme(brightness: Brightness.light, pureBlack: true);
      expect(light.colorScheme.surface, isNot(equals(Colors.black)));
    });

    test('a picked accent beats the Windows accent', () {
      const red = Color(0xFFD32F2F);
      final system = ColorScheme.fromSeed(seedColor: Colors.green);
      final picked = buildTheme(
        brightness: Brightness.light,
        system: system,
        accent: red,
      );
      final fromRed = ColorScheme.fromSeed(seedColor: red);
      expect(picked.colorScheme.primary, fromRed.primary);
    });
  });

  group('settings screen', () {
    Future<AppModel> show(WidgetTester tester) async {
      tester.view.physicalSize = const Size(420, 640);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final engine = FakeEngineController();
      final model = AppModel(engine: engine, presets: const []);
      addTearDown(() async {
        model.dispose();
        await engine.dispose();
      });
      await tester.pumpWidget(
        MaterialApp(
          theme: SplitPassApp.theme(null, Brightness.light),
          home: Scaffold(
            body: SettingsPage(model: model, version: '1.0'),
          ),
        ),
      );
      await tester.pump();
      return model;
    }

    Future<void> tapSwatch(WidgetTester tester, String label) async {
      final swatch = find.bySemanticsLabel(label);
      await tester.ensureVisible(swatch);
      await tester.pump();
      await tester.tap(swatch);
      await tester.pump();
    }

    testWidgets('pure black switch and preset swatches', (tester) async {
      final model = await show(tester);

      final toggle = find.text(S.pureBlack);
      await tester.ensureVisible(toggle);
      await tester.pump();
      await tester.tap(toggle);
      await tester.pump();
      expect(model.settings.pureBlack, isTrue);

      final teal = accentPresets.firstWhere((p) => p.name == 'Teal');
      await tapSwatch(tester, S.accentNamed(teal.name));
      expect(model.settings.accent?.toARGB32(), teal.color.toARGB32());

      await tapSwatch(tester, S.accentWindows);
      expect(model.settings.accent, isNull);
    });

    testWidgets('custom colour from the hex field', (tester) async {
      final model = await show(tester);
      await tapSwatch(tester, S.accentCustom);
      await tester.pumpAndSettle();
      expect(find.byType(ColorPickerDialog), findsOneWidget);

      final hex = find.widgetWithText(TextField, S.hexLabel);
      final use = find.widgetWithText(FilledButton, S.useColor);

      await tester.enterText(hex, '#12');
      await tester.pump();
      expect(find.text(S.hexInvalid), findsOneWidget);
      expect(tester.widget<FilledButton>(use).onPressed, isNull);

      await tester.enterText(hex, '#7E57C2');
      await tester.pump();
      expect(tester.widget<FilledButton>(use).onPressed, isNotNull);
      await tester.tap(use);
      await tester.pumpAndSettle();

      expect(find.byType(ColorPickerDialog), findsNothing);
      expect(colorToHex(model.settings.accent!), '#7E57C2');
    });
  });
}
