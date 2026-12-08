import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../core/profile.dart';
import '../app_model.dart';
import '../strings.dart';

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
            const _Header(S.startup),
            const SwitchListTile(
              value: false,
              onChanged: null,
              title: Text(S.startWithWindows),
              subtitle: Text(S.startWithWindowsSoon),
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
