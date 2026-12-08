import 'dart:async';

import 'package:flutter/material.dart' show Color, ThemeMode;
import 'package:flutter/foundation.dart';

import '../core/autostart.dart';
import '../core/profile.dart';
import '../core/settings_store.dart';
import '../core/targets.dart';
import '../engines/diagnostics.dart';
import '../engines/engine.dart';
import 'strings.dart';

/// Why a custom entry was refused, in the words shown under the field.
typedef AddResult = String?;

/// Everything the screens read and do: settings, targets and the engine.
///
/// Built against [EngineController]: the app passes the real [ModeEngine],
/// tests pass a fake.
class AppModel extends ChangeNotifier {
  AppModel({
    required this.engine,
    required this.presets,
    Settings? settings,
    this.store,
    this.diagnostics,
    this.autostart,
    DateTime Function()? clock,
  }) : _settings = settings ?? Settings(),
       _clock = clock ?? DateTime.now {
    _stateSub = engine.state.listen(_onEngineState);
    _learnHome();
  }

  final EngineController engine;
  final List<Target> presets;
  final SettingsStore? store;

  /// Runs the Check sheet. Null hides the Check button.
  final Diagnostics? diagnostics;

  /// Sets up Start with Windows. When null (in tests), the switch only
  /// remembers the choice.
  final Autostart? autostart;
  final DateTime Function() _clock;

  Settings _settings;
  DateTime? _connectedAt;
  late final StreamSubscription<EngineState> _stateSub;
  int _nextCustomId = 0;

  Settings get settings => _settings;
  EngineState get state => engine.current;
  String? get failure => engine.failure;
  DateTime? get connectedAt => _connectedAt;
  bool get lightMode => _settings.mode == Mode.light;

  /// True while the engine is doing anything; the mode can't change then.
  bool get busy => state != EngineState.stopped && state != EngineState.failed;

  List<Target> get activeTargets => _settings.activeTargets(presets);
  Profile get profile => _settings.profile(presets);

  /// What the route map lists: names of the targets that the current mode
  /// can act on.
  List<String> get routedNames => [
    for (final t in activeTargets)
      if (lightMode ? t.domains.isNotEmpty : !t.isEmpty) t.name,
  ];

  /// Why Connect is unavailable, or null when it can be pressed.
  String? get blockedReason {
    if (activeTargets.isEmpty) return S.noTargetsBody;
    if (profile.isEmpty) return S.noWebsitesBody;
    return null;
  }

  bool isPresetOn(Target preset) =>
      _settings.enabledPresets.contains(preset.id);

  Future<void> toggleConnection() async {
    switch (state) {
      case EngineState.stopped:
      case EngineState.failed:
        if (blockedReason != null) return;
        await engine.start(profile);
      case EngineState.running:
      case EngineState.starting:
        await engine.stop();
      case EngineState.stopping:
        return;
    }
  }

  void setLightMode(bool light) {
    if (busy) return;
    _update(_settings.copyWith(mode: light ? Mode.light : Mode.full));
    if (state == EngineState.failed) unawaited(engine.stop());
  }

  void setPreset(Target preset, bool on) {
    final ids = {..._settings.enabledPresets};
    on ? ids.add(preset.id) : ids.remove(preset.id);
    _update(_settings.copyWith(enabledPresets: ids));
  }

  /// Adds a program picked from disk. Returns an error message or null.
  AddResult addApp(String path) {
    final process = normalizeProcess(path);
    if (process == null) return S.appInvalid;
    if (_settings.customTargets.any((t) => t.processes.contains(process))) {
      return S.alreadyAdded;
    }
    final name = process.substring(0, process.length - 4);
    _addCustom(
      Target(id: _newId(), name: _titleCase(name), processes: [process]),
    );
    return null;
  }

  /// Adds a typed website. Returns an error message or null.
  AddResult addWebsite(String input) {
    final domain = normalizeDomain(input);
    if (domain == null) return S.siteInvalid;
    if (_settings.customTargets.any((t) => t.domains.contains(domain))) {
      return S.alreadyAdded;
    }
    _addCustom(Target(id: _newId(), name: domain, domains: [domain]));
    return null;
  }

  void removeCustom(Target target) {
    _update(
      _settings.copyWith(
        customTargets: _settings.customTargets.where((t) => t.id != target.id),
      ),
    );
  }

  /// Saves the WARP endpoint that passed the health check, so the next
  /// connect tries it first.
  void rememberEndpoint(WarpEndpoint endpoint) {
    if (_settings.endpoint == endpoint) return;
    _update(_settings.copyWith(endpoint: endpoint));
  }

  /// Runs the checks behind the Check button.
  Future<List<CheckResult>> runChecks() async {
    final diagnostics = this.diagnostics;
    if (diagnostics == null) return const [];
    return diagnostics.run(
      targets: activeTargets,
      mode: _settings.mode,
      connected: state == EngineState.running,
    );
  }

  void setTheme(ThemeMode theme) => _update(_settings.copyWith(theme: theme));

  /// Sets the accent colour; null goes back to the Windows accent.
  void setAccent(Color? accent) => _update(
    accent == null
        ? _settings.copyWith(clearAccent: true)
        : _settings.copyWith(accent: accent),
  );

  void setPureBlack(bool on) => _update(_settings.copyWith(pureBlack: on));

  void setCloseToTray(bool on) => _update(_settings.copyWith(closeToTray: on));

  void setConnectOnStart(bool on) =>
      _update(_settings.copyWith(connectOnStart: on));

  bool _autostartBusy = false;

  /// True while the start-up task is being changed.
  bool get autostartBusy => _autostartBusy;

  /// Turns Start with Windows on or off. The choice is saved only when
  /// Windows accepted it; otherwise the error message comes back.
  Future<String?> setAutostart(bool on) async {
    if (_autostartBusy) return null;
    _autostartBusy = true;
    notifyListeners();
    try {
      final task = autostart;
      final error = task == null
          ? null
          : on
          ? await task.enable()
          : await task.disable();
      if (error == null) _update(_settings.copyWith(autostart: on));
      return error;
    } finally {
      _autostartBusy = false;
      notifyListeners();
    }
  }

  /// At start: rewrites the start-up task so it points at this copy of the
  /// app, in case its folder moved since the task was made.
  Future<void> refreshAutostart() async {
    final task = autostart;
    if (task != null && _settings.autostart) await task.enable();
  }

  void setStrategy(DpiStrategy strategy) =>
      _update(_settings.copyWith(strategy: strategy));

  @override
  void dispose() {
    unawaited(_stateSub.cancel());
    super.dispose();
  }

  void _addCustom(Target target) {
    _update(
      _settings.copyWith(customTargets: [..._settings.customTargets, target]),
    );
  }

  String _newId() {
    final existing = _settings.customTargets.map((t) => t.id).toSet();
    String id;
    do {
      id = 'custom-${_clock().microsecondsSinceEpoch}-${_nextCustomId++}';
    } while (existing.contains(id));
    return id;
  }

  bool get _idle =>
      engine.current == EngineState.stopped ||
      engine.current == EngineState.failed;

  /// Where the plain connection comes out, for the region hint. Learned only
  /// while nothing is tunneled, and kept only if that is still true when the
  /// answer arrives.
  void _learnHome() {
    final diagnostics = this.diagnostics;
    if (diagnostics == null || !_idle) return;
    unawaited(diagnostics.learnHome(stillPlain: () => _idle));
  }

  void _onEngineState(EngineState state) {
    if (state == EngineState.stopped) _learnHome();
    if (state == EngineState.running) {
      _connectedAt ??= _clock();
    } else if (state != EngineState.stopping) {
      _connectedAt = null;
    }
    notifyListeners();
  }

  void _update(Settings next) {
    _settings = next;
    notifyListeners();
    final store = this.store;
    if (store != null) unawaited(store.save(next));
  }
}

String _titleCase(String name) =>
    name.isEmpty ? name : name[0].toUpperCase() + name.substring(1);
