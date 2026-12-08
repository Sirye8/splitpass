import 'package:animations/animations.dart';
import 'package:flutter/material.dart';
import 'package:window_manager/window_manager.dart';

import 'app_model.dart';
import 'apps/apps_page.dart';
import 'home/home_page.dart';
import 'motion.dart';
import 'settings/settings_page.dart';
import 'strings.dart';

/// The window: a custom title bar, the current tab, and the navigation bar.
class Shell extends StatefulWidget {
  const Shell({
    super.key,
    required this.model,
    this.version = '',
    this.onMinimize,
    this.onClose,
    this.pickExe,
  });

  final AppModel model;
  final String version;
  final VoidCallback? onMinimize;
  final VoidCallback? onClose;
  final PickExe? pickExe;

  @override
  State<Shell> createState() => _ShellState();
}

class _ShellState extends State<Shell> {
  int _tab = 0;

  void _go(int tab) => setState(() => _tab = tab);

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final page = switch (_tab) {
      0 => HomePage(model: widget.model, onOpenApps: () => _go(1)),
      1 => AppsPage(model: widget.model, pickExe: widget.pickExe),
      _ => SettingsPage(model: widget.model, version: widget.version),
    };

    return Scaffold(
      backgroundColor: scheme.surface,
      body: Column(
        children: [
          _TitleBar(onMinimize: widget.onMinimize, onClose: widget.onClose),
          Expanded(
            child: PageTransitionSwitcher(
              duration: Motion.of(context, Motion.quick),
              transitionBuilder: (child, primary, secondary) =>
                  SharedAxisTransition(
                    animation: primary,
                    secondaryAnimation: secondary,
                    transitionType: SharedAxisTransitionType.horizontal,
                    fillColor: scheme.surface,
                    child: child,
                  ),
              child: KeyedSubtree(key: ValueKey(_tab), child: page),
            ),
          ),
        ],
      ),
      bottomNavigationBar: NavigationBar(
        selectedIndex: _tab,
        onDestinationSelected: _go,
        height: 68,
        labelBehavior: NavigationDestinationLabelBehavior.alwaysShow,
        destinations: const [
          NavigationDestination(
            icon: Icon(Icons.power_settings_new_rounded),
            label: S.home,
          ),
          NavigationDestination(
            icon: Icon(Icons.apps_outlined),
            selectedIcon: Icon(Icons.apps_rounded),
            label: S.apps,
          ),
          NavigationDestination(
            icon: Icon(Icons.settings_outlined),
            selectedIcon: Icon(Icons.settings_rounded),
            label: S.settings,
          ),
        ],
      ),
    );
  }
}

class _TitleBar extends StatelessWidget {
  const _TitleBar({this.onMinimize, this.onClose});

  final VoidCallback? onMinimize;
  final VoidCallback? onClose;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    return Container(
      height: 40,
      color: scheme.surfaceContainer,
      child: Row(
        children: [
          Expanded(
            child: DragToMoveArea(
              child: Padding(
                padding: const EdgeInsets.only(left: 16),
                child: Row(
                  children: [
                    Icon(
                      Icons.call_split_rounded,
                      size: 18,
                      color: scheme.primary,
                    ),
                    const SizedBox(width: 8),
                    Text(
                      S.appName,
                      style: text.titleSmall?.copyWith(
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
          _WindowButton(
            icon: Icons.remove_rounded,
            tooltip: S.minimize,
            onPressed: onMinimize,
          ),
          _WindowButton(
            icon: Icons.close_rounded,
            tooltip: S.close,
            onPressed: onClose,
            danger: true,
          ),
        ],
      ),
    );
  }
}

class _WindowButton extends StatelessWidget {
  const _WindowButton({
    required this.icon,
    required this.tooltip,
    this.onPressed,
    this.danger = false,
  });

  final IconData icon;
  final String tooltip;
  final VoidCallback? onPressed;
  final bool danger;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Tooltip(
      message: tooltip,
      child: SizedBox(
        width: 46,
        height: 40,
        child: TextButton(
          onPressed: onPressed,
          style:
              TextButton.styleFrom(
                shape: const RoundedRectangleBorder(),
                foregroundColor: scheme.onSurface,
                padding: EdgeInsets.zero,
              ).copyWith(
                backgroundColor: WidgetStateProperty.resolveWith(
                  (states) => danger && states.contains(WidgetState.hovered)
                      ? scheme.error
                      : null,
                ),
                foregroundColor: WidgetStateProperty.resolveWith(
                  (states) => danger && states.contains(WidgetState.hovered)
                      ? scheme.onError
                      : scheme.onSurface,
                ),
              ),
          child: Icon(icon, size: 18, semanticLabel: tooltip),
        ),
      ),
    );
  }
}
