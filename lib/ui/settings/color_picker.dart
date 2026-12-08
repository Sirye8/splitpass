import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../core/settings_store.dart' show colorFromHex, colorToHex;
import '../strings.dart';

/// Opens the custom colour picker. Returns the chosen colour, or null when
/// cancelled.
Future<Color?> showColorPicker(BuildContext context, Color initial) =>
    showDialog<Color>(
      context: context,
      builder: (context) => ColorPickerDialog(initial: initial),
    );

/// Hue, strength and brightness sliders with a hex field, and a preview of
/// what Material builds from the colour: the app uses it as a seed, so the
/// buttons come out calmer than a very bright pick.
class ColorPickerDialog extends StatefulWidget {
  const ColorPickerDialog({super.key, required this.initial});

  final Color initial;

  @override
  State<ColorPickerDialog> createState() => _ColorPickerDialogState();
}

class _ColorPickerDialogState extends State<ColorPickerDialog> {
  late HSVColor _hsv = HSVColor.fromColor(widget.initial);
  late final _hex = TextEditingController(text: colorToHex(widget.initial));
  String? _hexError;

  Color get _color => _hsv.toColor();

  void _setHsv(HSVColor hsv) {
    setState(() {
      _hsv = hsv;
      _hexError = null;
      _hex.text = colorToHex(_color);
    });
  }

  void _typedHex(String text) {
    final color = colorFromHex(text);
    setState(() {
      if (color == null) {
        _hexError = text.trim().isEmpty ? null : S.hexInvalid;
      } else {
        _hexError = null;
        _hsv = HSVColor.fromColor(color);
      }
    });
  }

  @override
  void dispose() {
    _hex.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final brightness = Theme.of(context).brightness;
    final preview = ColorScheme.fromSeed(
      seedColor: _color,
      brightness: brightness,
    );
    final text = Theme.of(context).textTheme;

    return AlertDialog(
      title: const Text(S.customColor),
      content: SizedBox(
        width: 320,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                children: [
                  Semantics(
                    label: S.colorPreview(colorToHex(_color)),
                    excludeSemantics: true,
                    child: Container(
                      width: 56,
                      height: 56,
                      decoration: BoxDecoration(
                        color: _color,
                        shape: BoxShape.circle,
                        border: Border.all(color: preview.outlineVariant),
                      ),
                    ),
                  ),
                  const SizedBox(width: 16),
                  // What buttons and chips will look like.
                  Expanded(
                    child: Wrap(
                      spacing: 6,
                      runSpacing: 6,
                      children: [
                        _Sample(
                          S.previewButton,
                          preview.primary,
                          preview.onPrimary,
                        ),
                        _Sample(
                          S.previewChip,
                          preview.primaryContainer,
                          preview.onPrimaryContainer,
                        ),
                      ],
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 20),
              _GradientSlider(
                label: S.hue,
                value: _hsv.hue,
                max: 360,
                thumb: HSVColor.fromAHSV(1, _hsv.hue, 1, 1).toColor(),
                colors: [
                  for (var h = 0; h <= 360; h += 60)
                    HSVColor.fromAHSV(1, h.toDouble(), 1, 1).toColor(),
                ],
                onChanged: (v) => _setHsv(_hsv.withHue(v)),
              ),
              _GradientSlider(
                label: S.strength,
                value: _hsv.saturation,
                thumb: _hsv.toColor(),
                colors: [
                  _hsv.withSaturation(0).toColor(),
                  _hsv.withSaturation(1).toColor(),
                ],
                onChanged: (v) => _setHsv(_hsv.withSaturation(v)),
              ),
              _GradientSlider(
                label: S.brightness,
                value: _hsv.value,
                thumb: _hsv.toColor(),
                colors: [Colors.black, _hsv.withValue(1).toColor()],
                onChanged: (v) => _setHsv(_hsv.withValue(v)),
              ),
              const SizedBox(height: 8),
              TextField(
                controller: _hex,
                onChanged: _typedHex,
                maxLength: 7,
                inputFormatters: [
                  FilteringTextInputFormatter.allow(RegExp('[#0-9a-fA-F]')),
                ],
                style: text.bodyLarge?.copyWith(
                  fontFeatures: const [FontFeature.tabularFigures()],
                ),
                decoration: InputDecoration(
                  labelText: S.hexLabel,
                  errorText: _hexError,
                  counterText: '',
                  border: const OutlineInputBorder(),
                  isDense: true,
                ),
              ),
            ],
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text(S.cancel),
        ),
        FilledButton(
          onPressed: _hexError == null
              ? () => Navigator.of(context).pop(_color)
              : null,
          child: const Text(S.useColor),
        ),
      ],
    );
  }
}

class _Sample extends StatelessWidget {
  const _Sample(this.label, this.fill, this.ink);

  final String label;
  final Color fill;
  final Color ink;

  @override
  Widget build(BuildContext context) => Container(
    padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
    decoration: BoxDecoration(
      color: fill,
      borderRadius: BorderRadius.circular(16),
    ),
    child: Text(
      label,
      style: Theme.of(
        context,
      ).textTheme.labelLarge?.copyWith(color: ink, fontWeight: FontWeight.w600),
    ),
  );
}

/// A slider whose track shows the colours it moves through.
class _GradientSlider extends StatelessWidget {
  const _GradientSlider({
    required this.label,
    required this.value,
    required this.colors,
    required this.onChanged,
    required this.thumb,
    this.max = 1,
  });

  final String label;
  final double value;
  final double max;
  final List<Color> colors;

  /// The colour the thumb shows: the colour the slider has picked so far.
  final Color thumb;
  final ValueChanged<double> onChanged;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        ExcludeSemantics(
          child: Text(label, style: Theme.of(context).textTheme.labelLarge),
        ),
        SizedBox(
          height: 40,
          child: Stack(
            alignment: Alignment.center,
            children: [
              Padding(
                // Matches the slider's own side padding.
                padding: const EdgeInsets.symmetric(horizontal: 12),
                child: Container(
                  height: 12,
                  decoration: BoxDecoration(
                    borderRadius: BorderRadius.circular(6),
                    gradient: LinearGradient(colors: colors),
                    border: Border.all(color: scheme.outlineVariant),
                  ),
                ),
              ),
              Semantics(
                label: label,
                child: SliderTheme(
                  data: SliderTheme.of(context).copyWith(
                    trackHeight: 12,
                    activeTrackColor: Colors.transparent,
                    inactiveTrackColor: Colors.transparent,
                    overlayColor: scheme.primary.withValues(alpha: 0.12),
                    thumbShape: _RingThumb(thumb),
                    trackShape: const RectangularSliderTrackShape(),
                  ),
                  child: Slider(
                    value: value.clamp(0, max),
                    max: max,
                    semanticFormatterCallback: (v) => max == 360
                        ? '${v.round()} degrees'
                        : '${(v / max * 100).round()} percent',
                    onChanged: onChanged,
                  ),
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }
}

/// A thumb filled with the colour it stands on, in a white ring with a thin
/// dark edge, so it reads on any part of the track and on any background.
class _RingThumb extends SliderComponentShape {
  const _RingThumb(this.color);

  final Color color;
  static const radius = 11.0;

  @override
  Size getPreferredSize(bool isEnabled, bool isDiscrete) =>
      const Size.fromRadius(radius);

  @override
  void paint(
    PaintingContext context,
    Offset center, {
    required Animation<double> activationAnimation,
    required Animation<double> enableAnimation,
    required bool isDiscrete,
    required TextPainter labelPainter,
    required RenderBox parentBox,
    required SliderThemeData sliderTheme,
    required TextDirection textDirection,
    required double value,
    required double textScaleFactor,
    required Size sizeWithOverflow,
  }) {
    final canvas = context.canvas;
    canvas
      ..drawCircle(center, radius + 1, Paint()..color = const Color(0x99000000))
      ..drawCircle(center, radius, Paint()..color = Colors.white)
      ..drawCircle(center, radius - 3, Paint()..color = color);
  }
}
