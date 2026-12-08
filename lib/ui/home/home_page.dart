import 'package:flutter/material.dart';

import '../../engines/engine.dart';
import '../app_model.dart';
import '../motion.dart';
import '../strings.dart';
import 'check_sheet.dart';
import 'connect_button.dart';
import 'route_map.dart';
import 'status_card.dart';

class HomePage extends StatelessWidget {
  const HomePage({super.key, required this.model, required this.onOpenApps});

  final AppModel model;
  final VoidCallback onOpenApps;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: model,
      builder: (context, _) {
        final state = model.state;
        final blocked = model.blockedReason;
        final canConnect = blocked == null || state != EngineState.stopped;

        final Widget bottom;
        if (state == EngineState.failed) {
          bottom = _ProblemCard(
            key: const ValueKey('failed'),
            title: S.statusFailed,
            body: '${model.failure ?? ''}\n${S.whatToTry}'.trim(),
            icon: Icons.error_outline_rounded,
            error: true,
            actions: [
              if (!model.lightMode)
                TextButton(
                  onPressed: () => model.setLightMode(true),
                  child: const Text(S.useLight),
                ),
            ],
          );
        } else if (blocked != null && state == EngineState.stopped) {
          bottom = _ProblemCard(
            key: const ValueKey('blocked'),
            title: S.noTargetsTitle,
            body: blocked,
            icon: Icons.apps_rounded,
            actions: [
              FilledButton.tonal(
                onPressed: onOpenApps,
                child: const Text(S.openApps),
              ),
            ],
          );
        } else {
          bottom = StatusCard(
            key: const ValueKey('status'),
            state: state,
            lightMode: model.lightMode,
            appCount: model.routedNames.length,
            connectedAt: model.connectedAt,
            endpoint: model.settings.endpoint?.toString(),
          );
        }

        return SingleChildScrollView(
          padding: const EdgeInsets.fromLTRB(16, 8, 16, 16),
          child: Column(
            children: [
              Center(
                child: ConnectButton(
                  state: state,
                  enabled: canConnect,
                  onPressed: model.toggleConnection,
                ),
              ),
              const SizedBox(height: 4),
              _ModeNote(model: model),
              const SizedBox(height: 12),
              RouteMap(
                state: state,
                names: model.routedNames,
                lightMode: model.lightMode,
              ),
              const SizedBox(height: 12),
              AnimatedSwitcher(
                duration: Motion.of(context, Motion.quick),
                reverseDuration: Motion.of(context, Motion.exitQuick),
                switchInCurve: Motion.enter,
                switchOutCurve: Motion.exit,
                child: bottom,
              ),
              if (model.diagnostics != null &&
                  model.activeTargets.isNotEmpty) ...[
                const SizedBox(height: 4),
                TextButton.icon(
                  // Mid-switch the results would describe a moving target.
                  onPressed: state == EngineState.starting ||
                          state == EngineState.stopping
                      ? null
                      : () => showCheckSheet(context, model),
                  style: TextButton.styleFrom(minimumSize: const Size(48, 40)),
                  icon: const Icon(Icons.network_check_rounded),
                  label: const Text(S.check),
                ),
              ],
            ],
          ),
        );
      },
    );
  }
}

class _ModeNote extends StatelessWidget {
  const _ModeNote({required this.model});

  final AppModel model;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    final light = model.lightMode;
    final button = TextButton(
      onPressed: model.busy ? null : () => model.setLightMode(!light),
      style: TextButton.styleFrom(
        minimumSize: const Size(48, 40),
        padding: const EdgeInsets.symmetric(horizontal: 8),
      ),
      child: Text(light ? S.useFull : S.useLight),
    );
    return Wrap(
      alignment: WrapAlignment.center,
      crossAxisAlignment: WrapCrossAlignment.center,
      spacing: 4,
      children: [
        AnimatedSwitcher(
          duration: Motion.of(context, Motion.quick),
          child: Text(
            light ? S.lightNote : S.fullNote,
            key: ValueKey(light),
            textAlign: TextAlign.center,
            style: text.bodyMedium?.copyWith(color: scheme.onSurfaceVariant),
          ),
        ),
        model.busy ? Tooltip(message: S.modeLocked, child: button) : button,
      ],
    );
  }
}

class _ProblemCard extends StatelessWidget {
  const _ProblemCard({
    super.key,
    required this.title,
    required this.body,
    required this.icon,
    required this.actions,
    this.error = false,
  });

  final String title;
  final String body;
  final IconData icon;
  final List<Widget> actions;
  final bool error;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    final tint = error ? scheme.error : scheme.primary;
    return Card.filled(
      margin: EdgeInsets.zero,
      color: error
          ? scheme.errorContainer.withValues(alpha: 0.55)
          : scheme.surfaceContainer,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(16)),
      child: Padding(
        padding: const EdgeInsets.fromLTRB(16, 12, 8, 4),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Icon(icon, color: tint, size: 22),
                const SizedBox(width: 12),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        title,
                        style: text.titleSmall?.copyWith(
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                      const SizedBox(height: 2),
                      Text(
                        body,
                        style: text.bodySmall?.copyWith(
                          color: error
                              ? scheme.onErrorContainer
                              : scheme.onSurfaceVariant,
                        ),
                      ),
                    ],
                  ),
                ),
              ],
            ),
            Align(
              alignment: Alignment.centerRight,
              child: Wrap(spacing: 4, children: actions),
            ),
          ],
        ),
      ),
    );
  }
}
