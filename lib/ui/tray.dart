import 'dart:async';

import 'package:tray_manager/tray_manager.dart';
import 'package:window_manager/window_manager.dart';

import '../engines/engine.dart';
import 'app_model.dart';
import 'strings.dart';

/// The tray icon and its menu, and what the window's close button does.
///
/// The icon is grey while off and blue while on. Left click opens the
/// window; right click shows Open, Connect or Disconnect, and Quit. With
/// "Keep running in the tray" on, closing the window only hides it; Quit
/// (or closing with the option off) stops the engine before the app exits.
class AppTray with TrayListener, WindowListener {
  AppTray(this.model);

  final AppModel model;

  static const _onIcon = 'assets/tray/tray_on.ico';
  static const _offIcon = 'assets/tray/tray_off.ico';

  bool _quitting = false;
  String? _shown;

  Future<void> init() async {
    trayManager.addListener(this);
    windowManager.addListener(this);
    // Every way of closing (the X, Alt+F4, the taskbar) comes through
    // onWindowClose, so the engine is never left running by accident.
    await windowManager.setPreventClose(true);
    model.addListener(_refresh);
    await _refresh();
  }

  Future<void> _refresh() async {
    final state = model.state;
    final on = state == EngineState.running;
    final status = switch (state) {
      EngineState.running =>
        '${S.statusOn} (${model.lightMode ? S.light : S.full})',
      EngineState.starting => S.statusStarting,
      EngineState.stopping => S.statusStopping,
      EngineState.failed => S.statusFailed,
      EngineState.stopped => S.statusOff,
    };
    final connected =
        state == EngineState.running || state == EngineState.starting;
    final canToggle =
        state != EngineState.stopping &&
        (connected || model.blockedReason == null);

    // The model notifies often; only talk to the shell when something shows.
    final key = '$on|$status|$connected|$canToggle';
    if (key == _shown || _quitting) return;
    _shown = key;

    await trayManager.setIcon(on ? _onIcon : _offIcon);
    await trayManager.setToolTip(S.trayTooltip(status));
    await trayManager.setContextMenu(
      Menu(
        items: [
          MenuItem(key: 'open', label: S.trayOpen),
          MenuItem(
            key: 'toggle',
            label: connected ? S.disconnect : S.connect,
            disabled: !canToggle,
          ),
          MenuItem.separator(),
          MenuItem(key: 'quit', label: S.trayQuit),
        ],
      ),
    );
  }

  Future<void> show() async {
    await windowManager.show();
    await windowManager.focus();
  }

  /// Stops the engine, then removes the icon and ends the app.
  Future<void> quit() async {
    if (_quitting) return;
    _quitting = true;
    try {
      await windowManager.hide();
      await model.engine.stop().timeout(const Duration(seconds: 10));
    } catch (_) {
      // A slow or failing stop must not keep the app alive; the Job Object
      // takes the engines down with it.
    } finally {
      try {
        await trayManager.destroy();
      } finally {
        await windowManager.destroy();
      }
    }
  }

  @override
  void onTrayIconMouseDown() => unawaited(show());

  @override
  void onTrayIconRightMouseDown() => unawaited(trayManager.popUpContextMenu());

  @override
  void onTrayMenuItemClick(MenuItem menuItem) {
    switch (menuItem.key) {
      case 'open':
        unawaited(show());
      case 'toggle':
        unawaited(model.toggleConnection());
      case 'quit':
        unawaited(quit());
    }
  }

  @override
  Future<void> onWindowClose() async {
    if (model.settings.closeToTray && !_quitting) {
      await windowManager.hide();
    } else {
      await quit();
    }
  }
}
