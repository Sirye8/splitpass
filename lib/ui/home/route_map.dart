import 'dart:ui' show PathMetric;

import 'package:flutter/material.dart';

import '../../engines/engine.dart';
import '../motion.dart';
import '../strings.dart';

/// The signature of the home screen: this PC splits into two lanes. The
/// upper one carries the picked apps (through WARP in full mode, unblocked
/// in place in light mode); the lower one is everything else on the normal
/// connection. While connected, dots travel the upper lane; while
/// connecting, it draws itself; when connecting failed, it breaks.
class RouteMap extends StatefulWidget {
  const RouteMap({
    super.key,
    required this.state,
    required this.names,
    required this.lightMode,
  });

  final EngineState state;
  final List<String> names;
  final bool lightMode;

  /// How many app names fit on the lane before "+N".
  static const maxChips = 2;

  @override
  State<RouteMap> createState() => _RouteMapState();
}

class _RouteMapState extends State<RouteMap>
    with SingleTickerProviderStateMixin {
  late final AnimationController _flow = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 1800),
  );

  bool get _moving =>
      widget.state == EngineState.starting ||
      (widget.state == EngineState.running && !widget.lightMode);

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _sync();
  }

  @override
  void didUpdateWidget(RouteMap old) {
    super.didUpdateWidget(old);
    if (old.state != widget.state || old.lightMode != widget.lightMode) {
      _flow.value = 0;
    }
    _sync();
  }

  void _sync() {
    if (_moving && !Motion.off(context)) {
      if (!_flow.isAnimating) _flow.repeat();
    } else {
      _flow.stop();
    }
  }

  @override
  void dispose() {
    _flow.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    final names = widget.names;
    final empty = names.isEmpty;
    final on = widget.state == EngineState.running;
    final failed = widget.state == EngineState.failed;
    final laneLabel = widget.lightMode ? S.throughDpi : S.throughWarp;

    final shown = names.take(RouteMap.maxChips).toList();
    final hidden = names.length - shown.length;

    return Semantics(
      label: empty ? S.nothingPicked : S.routeSummary(widget.lightMode, names),
      excludeSemantics: true,
      child: SizedBox(
        height: 132,
        child: Stack(
          children: [
            Positioned.fill(
              child: AnimatedBuilder(
                animation: _flow,
                builder: (context, _) => CustomPaint(
                  painter: _LanePainter(
                    state: widget.state,
                    progress: _flow.value,
                    empty: empty,
                    lightMode: widget.lightMode,
                    still: Motion.off(context),
                    tunnel: failed
                        ? scheme.error
                        : on
                        ? scheme.primary
                        : scheme.primary.withValues(alpha: 0.45),
                    rest: scheme.outlineVariant,
                    dot: scheme.onPrimary,
                    dotHalo: scheme.primary,
                  ),
                ),
              ),
            ),
            // This PC.
            Positioned(
              left: 0,
              top: _LanePainter.mid - _LanePainter.nodeRadius,
              child: Container(
                width: _LanePainter.nodeRadius * 2,
                height: _LanePainter.nodeRadius * 2,
                decoration: BoxDecoration(
                  color: scheme.secondaryContainer,
                  shape: BoxShape.circle,
                ),
                child: Icon(
                  Icons.computer_rounded,
                  size: 22,
                  color: scheme.onSecondaryContainer,
                ),
              ),
            ),
            Positioned(
              left: 0,
              width: _LanePainter.nodeRadius * 2,
              top: _LanePainter.mid + _LanePainter.nodeRadius + 4,
              child: Text(
                S.thisPc,
                textAlign: TextAlign.center,
                maxLines: 1,
                style: text.labelSmall?.copyWith(
                  color: scheme.onSurfaceVariant,
                ),
              ),
            ),
            // Where each lane ends: its label over the picked apps, and the
            // normal connection beside everything else.
            Positioned(
              left: _LanePainter.chipsStart,
              right: 0,
              top: _LanePainter.topLane - 36,
              child: Text(
                laneLabel,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: text.labelSmall?.copyWith(
                  color: failed ? scheme.error : scheme.primary,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ),
            Positioned(
              left: _LanePainter.chipsStart,
              right: 0,
              top: _LanePainter.topLane - 16,
              height: 32,
              child: empty
                  ? Align(
                      alignment: Alignment.centerLeft,
                      child: Text(
                        S.nothingPicked,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: text.bodySmall?.copyWith(
                          color: scheme.onSurfaceVariant,
                        ),
                      ),
                    )
                  : Row(
                      children: [
                        for (final name in shown)
                          Flexible(
                            child: Padding(
                              padding: const EdgeInsets.only(right: 6),
                              child: _Chip(label: name, lit: on),
                            ),
                          ),
                        if (hidden > 0)
                          _Chip(label: S.moreApps(hidden), lit: on),
                      ],
                    ),
            ),
            Positioned(
              left: _LanePainter.chipsStart,
              right: 0,
              top: _LanePainter.bottomLane - 16,
              height: 32,
              child: Row(
                children: [
                  const _Chip(label: S.everythingElse, lit: false, quiet: true),
                  const SizedBox(width: 8),
                  Flexible(
                    child: Text(
                      S.normal,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: text.labelSmall?.copyWith(
                        color: scheme.onSurfaceVariant,
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _Chip extends StatelessWidget {
  const _Chip({required this.label, required this.lit, this.quiet = false});

  final String label;
  final bool lit;
  final bool quiet;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final fill = quiet
        ? scheme.surfaceContainerHigh
        : lit
        ? scheme.primary
        : scheme.primaryContainer;
    final ink = quiet
        ? scheme.onSurfaceVariant
        : lit
        ? scheme.onPrimary
        : scheme.onPrimaryContainer;
    return AnimatedContainer(
      duration: Motion.of(context, Motion.quick),
      curve: Motion.curve,
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
      decoration: BoxDecoration(
        color: fill,
        borderRadius: BorderRadius.circular(16),
      ),
      child: Text(
        label,
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: Theme.of(context).textTheme.labelLarge?.copyWith(
          color: ink,
          fontWeight: FontWeight.w600,
        ),
      ),
    );
  }
}

class _LanePainter extends CustomPainter {
  _LanePainter({
    required this.state,
    required this.progress,
    required this.empty,
    required this.lightMode,
    required this.still,
    required this.tunnel,
    required this.rest,
    required this.dot,
    required this.dotHalo,
  });

  static const nodeRadius = 24.0;
  static const topLane = 46.0;
  static const bottomLane = 104.0;
  static const mid = (topLane + bottomLane) / 2;
  static const laneStart = 76.0;
  static const chipsStart = 132.0;

  final EngineState state;
  final double progress;
  final bool empty;
  final bool lightMode;
  final bool still;
  final Color tunnel;
  final Color rest;
  final Color dot;
  final Color dotHalo;

  Path _lane(double y) {
    const x0 = nodeRadius * 2 + 2;
    return Path()
      ..moveTo(x0, mid)
      ..cubicTo(x0 + 18, mid, laneStart - 14, y, laneStart, y)
      ..lineTo(chipsStart - 6, y);
  }

  @override
  void paint(Canvas canvas, Size size) {
    final restPaint = Paint()
      ..color = rest
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2
      ..strokeCap = StrokeCap.round;
    canvas.drawPath(_lane(bottomLane), restPaint);

    final lane = _lane(topLane);
    final metric = lane.computeMetrics().first;
    final paint = Paint()
      ..color = empty ? rest : tunnel
      ..style = PaintingStyle.stroke
      ..strokeWidth = state == EngineState.running ? 4 : 3
      ..strokeCap = StrokeCap.round;

    if (empty) {
      _dashed(canvas, metric, paint);
      return;
    }
    switch (state) {
      case EngineState.starting:
        final drawn = still ? 1.0 : progress;
        canvas.drawPath(metric.extractPath(0, metric.length * drawn), paint);
      case EngineState.failed:
        // The lane breaks in the middle.
        final gapStart = metric.length * 0.55;
        final gapEnd = metric.length * 0.72;
        canvas
          ..drawPath(metric.extractPath(0, gapStart), paint)
          ..drawPath(metric.extractPath(gapEnd, metric.length), paint);
      case EngineState.running:
        canvas.drawPath(lane, paint);
        if (!lightMode) _dots(canvas, metric);
      case EngineState.stopped:
      case EngineState.stopping:
        canvas.drawPath(lane, paint);
    }
  }

  void _dots(Canvas canvas, PathMetric metric) {
    final halo = Paint()..color = dotHalo;
    final core = Paint()..color = dot;
    const count = 3;
    for (var i = 0; i < count; i++) {
      final t = still ? (i + 0.5) / count : (progress + i / count) % 1.0;
      final tangent = metric.getTangentForOffset(metric.length * t);
      if (tangent == null) continue;
      canvas
        ..drawCircle(tangent.position, 5, halo)
        ..drawCircle(tangent.position, 2.5, core);
    }
  }

  void _dashed(Canvas canvas, PathMetric metric, Paint paint) {
    const dash = 6.0;
    const gap = 6.0;
    for (var d = 0.0; d < metric.length; d += dash + gap) {
      canvas.drawPath(metric.extractPath(d, d + dash), paint);
    }
  }

  @override
  bool shouldRepaint(_LanePainter old) =>
      old.state != state ||
      old.progress != progress ||
      old.empty != empty ||
      old.lightMode != lightMode ||
      old.still != still ||
      old.tunnel != tunnel ||
      old.rest != rest;
}
