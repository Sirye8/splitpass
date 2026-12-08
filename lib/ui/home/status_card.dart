import 'dart:async';

import 'package:flutter/material.dart';

import '../../engines/engine.dart';
import '../strings.dart';

/// One compact card: state on the left, uptime or app count on the right,
/// and the mode (and WARP endpoint in full mode) underneath.
class StatusCard extends StatefulWidget {
  const StatusCard({
    super.key,
    required this.state,
    required this.lightMode,
    required this.appCount,
    required this.connectedAt,
    this.endpoint,
    DateTime Function()? clock,
  }) : clock = clock ?? DateTime.now;

  final EngineState state;
  final bool lightMode;
  final int appCount;
  final DateTime? connectedAt;
  final String? endpoint;
  final DateTime Function() clock;

  @override
  State<StatusCard> createState() => _StatusCardState();
}

class _StatusCardState extends State<StatusCard> {
  Timer? _ticker;

  @override
  void initState() {
    super.initState();
    _syncTicker();
  }

  @override
  void didUpdateWidget(StatusCard old) {
    super.didUpdateWidget(old);
    _syncTicker();
  }

  void _syncTicker() {
    if (widget.connectedAt != null) {
      _ticker ??= Timer.periodic(const Duration(seconds: 1), (_) {
        if (mounted) setState(() {});
      });
    } else {
      _ticker?.cancel();
      _ticker = null;
    }
  }

  @override
  void dispose() {
    _ticker?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    final (label, color) = switch (widget.state) {
      EngineState.stopped => (S.statusOff, scheme.outline),
      EngineState.starting => (S.statusStarting, scheme.tertiary),
      EngineState.running => (S.statusOn, scheme.primary),
      EngineState.stopping => (S.statusStopping, scheme.tertiary),
      EngineState.failed => (S.statusFailed, scheme.error),
    };
    final since = widget.connectedAt;
    final right = since != null
        ? _formatUptime(widget.clock().difference(since))
        : S.appsCount(widget.appCount);
    final details = [
      '${S.mode}: ${widget.lightMode ? S.light : S.full}',
      if (!widget.lightMode)
        '${S.endpoint}: ${widget.endpoint ?? S.endpointAuto}',
    ].join('  ·  ');

    return Card.filled(
      margin: EdgeInsets.zero,
      color: scheme.surfaceContainer,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(16)),
      child: Padding(
        padding: const EdgeInsets.fromLTRB(16, 12, 16, 12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Container(
                  width: 10,
                  height: 10,
                  decoration: BoxDecoration(
                    color: color,
                    shape: BoxShape.circle,
                  ),
                ),
                const SizedBox(width: 10),
                Expanded(
                  child: Text(
                    label,
                    style: text.titleSmall?.copyWith(
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ),
                Semantics(
                  label: since != null ? '${S.uptime} $right' : right,
                  excludeSemantics: true,
                  child: Text(
                    right,
                    style: text.labelLarge?.copyWith(
                      color: scheme.onSurfaceVariant,
                      fontFeatures: const [FontFeature.tabularFigures()],
                    ),
                  ),
                ),
              ],
            ),
            const SizedBox(height: 4),
            Padding(
              padding: const EdgeInsets.only(left: 20),
              child: Text(
                details,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: text.bodySmall?.copyWith(color: scheme.onSurfaceVariant),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

String _formatUptime(Duration d) {
  final h = d.inHours;
  final m = d.inMinutes.remainder(60).toString().padLeft(2, '0');
  final s = d.inSeconds.remainder(60).toString().padLeft(2, '0');
  return h > 0 ? '$h:$m:$s' : '$m:$s';
}
