import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../core/profile.dart';
import '../app_model.dart';
import '../strings.dart';
import '../theme.dart';
import 'color_picker.dart';

class SettingsPage extends StatelessWidget {
  const SettingsPage({super.key, required this.model, this.version = ''});

  final AppModel model;

  /// Shown under About, for example `0.1`.
  final String version;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: model,
      builder: (context, _) {
        final settings = model.settings;
        return ListView(
          padding: const EdgeInsets.fromLTRB(0, 8, 0, 16),
          children: [
            const _Header(S.appearance),
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 4, 16, 8),
              child: SegmentedButton<ThemeMode>(
                showSelectedIcon: false,
                segments: const [
                  ButtonSegment(
                    value: ThemeMode.system,
                    label: Text(S.themeSystem),
                    icon: Icon(Icons.brightness_auto_rounded),
                  ),
                  ButtonSegment(
                    value: ThemeMode.light,
                    label: Text(S.themeLight),
                    icon: Icon(Icons.light_mode_rounded),
                  ),
                  ButtonSegment(
                    value: ThemeMode.dark,
                    label: Text(S.themeDark),
                    icon: Icon(Icons.dark_mode_rounded),
                  ),
                ],
                selected: {settings.theme},
                onSelectionChanged: (s) => model.setTheme(s.single),
              ),
            ),
            SwitchListTile(
              value: settings.pureBlack,
              onChanged: model.setPureBlack,
              title: const Text(S.pureBlack),
              subtitle: const Text(S.pureBlackHelp),
            ),
            _AccentPicker(model: model),
            const _Header(S.startup),
            SwitchListTile(
              value: settings.autostart,
              onChanged: model.autostartBusy
                  ? null
                  : (on) async {
                      final messenger = ScaffoldMessenger.of(context);
                      final error = await model.setAutostart(on);
                      if (error != null) {
                        messenger.showSnackBar(SnackBar(content: Text(error)));
                      }
                    },
              title: const Text(S.startWithWindows),
              subtitle: const Text(S.startWithWindowsHelp),
            ),
            SwitchListTile(
              value: settings.connectOnStart,
              onChanged: model.setConnectOnStart,
              title: const Text(S.connectOnStart),
              subtitle: const Text(S.connectOnStartHelp),
            ),
            SwitchListTile(
              value: settings.closeToTray,
              onChanged: model.setCloseToTray,
              title: const Text(S.closeToTray),
              subtitle: const Text(S.closeToTrayHelp),
            ),
            const _Header(S.advanced),
            ListTile(
              title: const Text(S.strategy),
              subtitle: const Text(S.strategyHelp),
              trailing: DropdownButton<DpiStrategy>(
                value: settings.strategy,
                underline: const SizedBox.shrink(),
                borderRadius: BorderRadius.circular(12),
                onChanged: (s) {
                  if (s != null) model.setStrategy(s);
                },
                items: const [
                  DropdownMenuItem(
                    value: DpiStrategy.mode9,
                    child: Text(S.strategy9),
                  ),
                  DropdownMenuItem(
                    value: DpiStrategy.mode7,
                    child: Text(S.strategy7),
                  ),
                  DropdownMenuItem(
                    value: DpiStrategy.mode5,
                    child: Text(S.strategy5),
                  ),
                ],
              ),
            ),
            ListTile(
              leading: const Icon(Icons.receipt_long_rounded),
              title: const Text(S.viewLogs),
              subtitle: const Text(S.viewLogsHelp),
              onTap: () => _showLogs(context, model.engine.recentLog),
            ),
            const _Header(S.about),
            ListTile(
              leading: const Icon(Icons.info_outline_rounded),
              title: Text(
                version.isEmpty ? S.appName : '${S.appName} $version',
              ),
              subtitle: const Text(S.aboutLine),
            ),
            ListTile(
              leading: const Icon(Icons.gavel_rounded),
              title: const Text(S.licenses),
              onTap: () => showLicensePage(
                context: context,
                applicationName: S.appName,
                applicationVersion: version,
              ),
            ),
          ],
        );
      },
    );
  }
}

void _showLogs(BuildContext context, List<String> lines) {
  showModalBottomSheet<void>(
    context: context,
    isScrollControlled: true,
    showDragHandle: true,
    builder: (context) {
      final scheme = Theme.of(context).colorScheme;
      final text = Theme.of(context).textTheme;
      return SizedBox(
        height: MediaQuery.sizeOf(context).height * 0.75,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(20, 0, 12, 8),
              child: Row(
                children: [
                  Expanded(
                    child: Semantics(
                      header: true,
                      child: Text(S.logsTitle, style: text.titleMedium),
                    ),
                  ),
                  TextButton.icon(
                    onPressed: lines.isEmpty
                        ? null
                        : () async {
                            await Clipboard.setData(
                              ClipboardData(text: lines.join('\n')),
                            );
                            if (context.mounted) {
                              ScaffoldMessenger.of(context).showSnackBar(
                                const SnackBar(content: Text(S.copied)),
                              );
                            }
                          },
                    icon: const Icon(Icons.copy_rounded, size: 18),
                    label: const Text(S.copyLogs),
                  ),
                ],
              ),
            ),
            Expanded(
              child: lines.isEmpty
                  ? Padding(
                      padding: const EdgeInsets.all(20),
                      child: Text(
                        S.logsEmpty,
                        style: text.bodyMedium?.copyWith(
                          color: scheme.onSurfaceVariant,
                        ),
                      ),
                    )
                  : Container(
                      margin: const EdgeInsets.fromLTRB(12, 0, 12, 12),
                      decoration: BoxDecoration(
                        color: scheme.surfaceContainerHighest,
                        borderRadius: BorderRadius.circular(12),
                      ),
                      child: SelectionArea(
                        child: ListView.builder(
                          padding: const EdgeInsets.all(12),
                          itemCount: lines.length,
                          itemBuilder: (context, i) => Text(
                            lines[i],
                            style: text.bodySmall?.copyWith(
                              fontFamily: 'Consolas',
                              fontFamilyFallback: const [
                                'Cascadia Mono',
                                'monospace',
                              ],
                              height: 1.4,
                            ),
                          ),
                        ),
                      ),
                    ),
            ),
          ],
        ),
      );
    },
  );
}

class _Header extends StatelessWidget {
  const _Header(this.title);

  final String title;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 16, 16, 4),
      child: Semantics(
        header: true,
        child: Text(
          title,
          style: Theme.of(context).textTheme.titleSmall?.copyWith(
            color: scheme.primary,
            fontWeight: FontWeight.w600,
          ),
        ),
      ),
    );
  }
}

/// Windows accent, the ready-made accents and a custom colour, as a row of
/// round swatches. The chosen one carries a check mark.
class _AccentPicker extends StatelessWidget {
  const _AccentPicker({required this.model});

  final AppModel model;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final accent = model.settings.accent;
    final custom = accent != null && presetFor(accent) == null;

    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 8, 16, 8),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(S.accent, style: Theme.of(context).textTheme.bodyLarge),
          const SizedBox(height: 12),
          Wrap(
            children: [
              _Swatch(
                label: S.accentWindows,
                selected: accent == null,
                // The live Windows accent is what the theme shows right now
                // when nothing is picked.
                color: accent == null ? scheme.primary : null,
                icon: Icons.desktop_windows_rounded,
                onTap: () => model.setAccent(null),
              ),
              for (final preset in accentPresets)
                _Swatch(
                  label: S.accentNamed(preset.name),
                  selected: accent?.toARGB32() == preset.color.toARGB32(),
                  color: preset.color,
                  onTap: () => model.setAccent(preset.color),
                ),
              _Swatch(
                label: S.accentCustom,
                selected: custom,
                color: custom ? accent : null,
                rainbow: !custom,
                icon: custom ? null : Icons.colorize_rounded,
                onTap: () async {
                  final picked = await showColorPicker(
                    context,
                    accent ?? scheme.primary,
                  );
                  if (picked != null) model.setAccent(picked);
                },
              ),
            ],
          ),
        ],
      ),
    );
  }
}

class _Swatch extends StatelessWidget {
  const _Swatch({
    required this.label,
    required this.selected,
    required this.onTap,
    this.color,
    this.icon,
    this.rainbow = false,
  });

  final String label;
  final bool selected;
  final VoidCallback onTap;
  final Color? color;
  final IconData? icon;
  final bool rainbow;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final fill = color ?? scheme.surfaceContainerHighest;
    // White or black, whichever reads on the swatch.
    final ink = ThemeData.estimateBrightnessForColor(fill) == Brightness.dark
        ? Colors.white
        : Colors.black;
    return Tooltip(
      message: label,
      child: Semantics(
        button: true,
        selected: selected,
        label: label,
        excludeSemantics: true,
        // 48 px hit area around a 40 px circle, so swatches meet the
        // tap-target guideline without looking oversized.
        child: InkResponse(
          onTap: onTap,
          radius: 24,
          child: SizedBox.square(
            dimension: 48,
            child: Center(
              child: AnimatedContainer(
                duration: const Duration(milliseconds: 150),
                width: 40,
                height: 40,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  color: rainbow ? null : fill,
                  gradient: rainbow
                      ? const SweepGradient(
                          colors: [
                            Color(0xFFE53935),
                            Color(0xFFFDD835),
                            Color(0xFF43A047),
                            Color(0xFF1E88E5),
                            Color(0xFF8E24AA),
                            Color(0xFFE53935),
                          ],
                        )
                      : null,
                  // A ring in the outline colour marks the chosen swatch, so it
                  // reads without relying on the swatch colour itself.
                  border: Border.all(
                    color: selected ? scheme.onSurface : scheme.outlineVariant,
                    width: selected ? 3 : 1,
                  ),
                ),
                child: selected
                    ? Icon(Icons.check_rounded, size: 20, color: ink)
                    : icon == null
                    ? null
                    : Icon(icon, size: 18, color: rainbow ? Colors.white : ink),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
