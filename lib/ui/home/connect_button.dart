import 'package:flutter/material.dart';

import '../../engines/engine.dart';
import '../motion.dart';
import '../strings.dart';

/// The big round button. It morphs colour, icon and label between off,
/// connecting, on and failed, and spins a ring while the engine works.
class ConnectButton extends StatelessWidget {
  const ConnectButton({
    super.key,
    required this.state,
    required this.enabled,
    required this.onPressed,
    this.size = 168,
  });

  final EngineState state;
  final bool enabled;
  final VoidCallback onPressed;
  final double size;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    final look = _Look.of(state, scheme, enabled: enabled);
    final working =
        state == EngineState.starting || state == EngineState.stopping;
    final duration = Motion.of(context, Motion.state);
    final quick = Motion.of(context, Motion.quick);
    final on = state == EngineState.running;

    return Semantics(
      button: true,
      enabled: enabled,
      toggled: on,
      label: look.label,
      hint: on ? S.disconnectHint : S.connectHint,
      excludeSemantics: true,
      child: SizedBox.square(
        dimension: size + 24,
        child: Stack(
          alignment: Alignment.center,
          children: [
            // The ring: a soft halo when on, a spinner while working.
            AnimatedOpacity(
              opacity: on ? 1 : 0,
              duration: duration,
              curve: Motion.curve,
              child: Container(
                width: size + 24,
                height: size + 24,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  color: scheme.primary.withValues(alpha: 0.14),
                ),
              ),
            ),
            if (working)
              SizedBox.square(
                dimension: size + 14,
                child: CircularProgressIndicator(
                  strokeWidth: 3,
                  strokeCap: StrokeCap.round,
                  color: scheme.primary,
                  value: Motion.off(context) ? 0.3 : null,
                ),
              ),
            _PressScale(
              enabled: enabled && state != EngineState.stopping,
              child: AnimatedContainer(
                duration: duration,
                curve: Motion.curve,
                width: size,
                height: size,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  color: look.fill,
                  boxShadow: enabled
                      ? [
                          // A soft, tinted lift rather than a grey drop.
                          BoxShadow(
                            color: look.fill.withValues(alpha: on ? 0.35 : 0.5),
                            offset: const Offset(0, 8),
                            blurRadius: 28,
                            spreadRadius: -8,
                          ),
                        ]
                      : null,
                ),
                child: Material(
                  type: MaterialType.transparency,
                  shape: const CircleBorder(),
                  clipBehavior: Clip.antiAlias,
                  child: InkWell(
                    onTap: enabled && state != EngineState.stopping
                        ? onPressed
                        : null,
                    customBorder: const CircleBorder(),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      mainAxisAlignment: MainAxisAlignment.center,
                      children: [
                        AnimatedSwitcher(
                          duration: quick,
                          switchInCurve: Motion.enter,
                          switchOutCurve: Motion.exit,
                          transitionBuilder: (child, animation) =>
                              ScaleTransition(
                                scale: Tween(
                                  begin: 0.6,
                                  end: 1.0,
                                ).animate(animation),
                                child: FadeTransition(
                                  opacity: animation,
                                  child: child,
                                ),
                              ),
                          child: Icon(
                            look.icon,
                            key: ValueKey(look.icon),
                            size: 44,
                            color: look.ink,
                          ),
                        ),
                        const SizedBox(height: 8),
                        AnimatedSwitcher(
                          duration: quick,
                          child: Text(
                            look.label,
                            key: ValueKey(look.label),
                            style: text.titleMedium?.copyWith(
                              color: look.ink,
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// Shrinks its child a little while pressed, so the disc feels physical.
/// Still when animations are off.
class _PressScale extends StatefulWidget {
  const _PressScale({required this.enabled, required this.child});

  final bool enabled;
  final Widget child;

  @override
  State<_PressScale> createState() => _PressScaleState();
}

class _PressScaleState extends State<_PressScale> {
  bool _down = false;

  void _set(bool down) {
    if (_down != down) setState(() => _down = down);
  }

  @override
  Widget build(BuildContext context) {
    final pressed = _down && widget.enabled && !Motion.off(context);
    return Listener(
      onPointerDown: (_) => _set(true),
      onPointerUp: (_) => _set(false),
      onPointerCancel: (_) => _set(false),
      child: AnimatedScale(
        scale: pressed ? 0.96 : 1,
        duration: const Duration(milliseconds: 120),
        curve: Curves.easeOut,
        child: widget.child,
      ),
    );
  }
}

class _Look {
  const _Look(this.fill, this.ink, this.icon, this.label);

  final Color fill;
  final Color ink;
  final IconData icon;
  final String label;

  static _Look of(
    EngineState state,
    ColorScheme scheme, {
    required bool enabled,
  }) {
    if (!enabled) {
      return _Look(
        scheme.surfaceContainerHighest,
        scheme.onSurfaceVariant,
        Icons.power_settings_new_rounded,
        S.connect,
      );
    }
    return switch (state) {
      EngineState.stopped => _Look(
        scheme.primaryContainer,
        scheme.onPrimaryContainer,
        Icons.power_settings_new_rounded,
        S.connect,
      ),
      EngineState.starting => _Look(
        scheme.primaryContainer,
        scheme.onPrimaryContainer,
        Icons.more_horiz_rounded,
        S.connecting,
      ),
      EngineState.running => _Look(
        scheme.primary,
        scheme.onPrimary,
        Icons.check_rounded,
        S.connected,
      ),
      EngineState.stopping => _Look(
        scheme.secondaryContainer,
        scheme.onSecondaryContainer,
        Icons.more_horiz_rounded,
        S.disconnecting,
      ),
      EngineState.failed => _Look(
        scheme.errorContainer,
        scheme.onErrorContainer,
        Icons.refresh_rounded,
        S.retry,
      ),
    };
  }
}
