import 'dart:async';

import '../core/profile.dart';
import 'conflicts.dart' show conflictMessage;
import 'engine.dart';

/// Checks one engine's files (by engine folder name) before it runs. Returns
/// a plain sentence for the first problem, or null.
typedef IntegrityCheck = Future<String?> Function(String engine);

/// Lists other VPN or tunnel adapters that would clash with full mode.
typedef ConflictFinder = Future<List<String>> Function();

/// The one engine the app talks to. It owns both modes:
///
/// - light mode runs [light] (GoodbyeDPI),
/// - full mode runs [full] (sing-box through WARP),
///
/// and only one of them is ever on. Starting in one mode first stops the
/// other and waits for it to finish, so WinDivert and the TUN adapter never
/// overlap. Before either runs as administrator, its files are checked
/// against their pinned hashes. Failures reach the screen as plain
/// sentences, never raw process output.
class ModeEngine implements EngineController {
  ModeEngine({
    required this.light,
    required this.full,
    IntegrityCheck? checkFiles,
    ConflictFinder? findConflicts,
    this.borrowWait = const Duration(seconds: 35),
  })  : _checkFiles = checkFiles,
        _findConflicts = findConflicts {
    _subs = [
      light.state.listen((s) => _fromEngine(light, s)),
      full.state.listen((s) => _fromEngine(full, s)),
      light.log.listen(_forwardLog),
      full.log.listen(_forwardLog),
    ];
  }

  final EngineController light;
  final EngineController full;
  final IntegrityCheck? _checkFiles;
  final ConflictFinder? _findConflicts;

  /// How long a start waits for a borrowed engine to be handed back (for
  /// example GoodbyeDPI still helping a cancelled WARP registration) before
  /// stopping it. Covers the WARP API's own timeouts.
  final Duration borrowWait;

  final _states = StreamController<EngineState>.broadcast();
  final _log = StreamController<String>.broadcast();
  final _ownLog = <String>[];
  late final List<StreamSubscription<Object>> _subs;

  /// The engine whose state the screen shows.
  EngineController? _active;
  EngineState _current = EngineState.stopped;
  String? _failure;

  /// Bumped by every start and stop, so a start that is still preparing
  /// notices it was cancelled.
  int _generation = 0;

  /// The mode that is on (or starting), or null when nothing runs.
  Mode? get activeMode => _active == null
      ? null
      : identical(_active, light)
          ? Mode.light
          : Mode.full;

  @override
  EngineState get current => _current;

  @override
  Stream<EngineState> get state => _states.stream;

  @override
  Stream<String> get log => _log.stream;

  @override
  List<String> get recentLog => [
        ..._ownLog,
        ...light.recentLog,
        ...full.recentLog,
      ];

  @override
  String? get failure => _failure;

  @override
  Future<void> start(Profile profile) async {
    if (_current == EngineState.starting || _current == EngineState.running) {
      return;
    }
    final generation = ++_generation;
    final target = profile.mode == Mode.light ? light : full;
    final other = identical(target, light) ? full : light;
    _active = target;
    _failure = null;
    _set(EngineState.starting);

    // One mode at a time: wait for the other one to be fully gone.
    if (other.current != EngineState.stopped) await other.stop();
    if (generation != _generation) return;

    // The target may still be on loan from a cancelled start (GoodbyeDPI
    // helping WARP register). Starting it now would only see "already
    // running" with the loan's settings, so let the loan end first.
    if (!_idle(target)) {
      await _whenIdle(target);
      if (generation != _generation) return;
      if (!_idle(target)) await target.stop();
      if (generation != _generation) return;
    }

    try {
      final problem = await _preflight(profile.mode);
      if (generation != _generation) return;
      if (problem != null) return _failWith(problem);

      await target.start(profile);
      if (generation != _generation) return;
      _fromEngine(target, target.current);
    } catch (e) {
      // Anything unexpected (a disk error, Windows refusing to decrypt the
      // WARP identity): take the engine down and say so, rather than
      // leaving the screen stuck on "Connecting".
      _note('Unexpected error while connecting: $e');
      try {
        await target.stop();
      } catch (_) {
        // Already reported; the Job Object cleans up if this fails too.
      }
      if (generation != _generation) return;
      _failWith('Something went wrong while connecting. Try again; if it '
          'keeps happening, the logs in Settings show what happened.');
    }
  }

  void _failWith(String problem) {
    _failure = problem;
    _note(problem);
    _set(EngineState.failed);
  }

  @override
  Future<void> stop() async {
    final generation = ++_generation;
    final active = _active;
    if (active == null || active.current == EngineState.stopped) {
      // Nothing of ours runs (for example, a preflight failure).
      await Future.wait([
        if (light.current != EngineState.stopped) light.stop(),
        if (full.current != EngineState.stopped) full.stop(),
      ]);
      if (generation == _generation) _active = null;
      _failure = null;
      _set(EngineState.stopped);
      return;
    }
    await active.stop();
    _fromEngine(active, active.current);
    // From here on neither engine is on screen, so a later start of the
    // other one (for example GoodbyeDPI helping WARP) can't show as ours.
    if (generation == _generation) _active = null;
  }

  @override
  Future<void> dispose() async {
    await stop();
    for (final sub in _subs) {
      await sub.cancel();
    }
    await light.dispose();
    await full.dispose();
    await _states.close();
    await _log.close();
  }

  Future<String?> _preflight(Mode mode) async {
    final check = _checkFiles;
    if (check != null) {
      final problem =
          await check(mode == Mode.light ? 'goodbyedpi' : 'sing-box');
      if (problem != null) return problem;
    }
    final find = _findConflicts;
    if (mode == Mode.full && find != null) {
      final others = await find();
      if (others.isNotEmpty) return conflictMessage(others);
    }
    return null;
  }

  static bool _idle(EngineController engine) =>
      engine.current == EngineState.stopped ||
      engine.current == EngineState.failed;

  Future<void> _whenIdle(EngineController engine) async {
    final idle = engine.state.firstWhere(
        (s) => s == EngineState.stopped || s == EngineState.failed);
    if (_idle(engine)) {
      idle.ignore(); // it got there before we listened
      return;
    }
    await idle.timeout(borrowWait, onTimeout: () => engine.current);
  }

  void _fromEngine(EngineController engine, EngineState state) {
    // Only the engine on screen counts. The other one may run briefly, for
    // example GoodbyeDPI helping WARP register during a full-mode start.
    if (!identical(engine, _active)) return;
    if (state == EngineState.failed) {
      _failure = explainFailure(engine.failure, engine.recentLog);
    } else if (state != EngineState.stopping) {
      _failure = null;
    }
    _set(state);
  }

  void _forwardLog(String line) {
    if (!_log.isClosed) _log.add(line);
  }

  void _note(String line) {
    _ownLog.add(line);
    if (_ownLog.length > 200) _ownLog.removeAt(0);
    _forwardLog(line);
  }

  void _set(EngineState state) {
    if (_current == state) return;
    _current = state;
    if (!_states.isClosed) _states.add(state);
  }
}

/// Turns an engine failure into what the user should read. Engine messages
/// that are already plain pass through; raw process failures are matched
/// against what their log says.
String explainFailure(String? failure, List<String> log) {
  final plain = failure?.trim();
  final raw = plain == null ||
      plain.isEmpty ||
      plain.contains('keeps stopping') ||
      plain.startsWith("Couldn't start");
  // The engines' own checks already speak plainly; keep them as they are.
  if (!raw) return plain;

  final text = [...log.reversed.take(40), plain ?? ''].join('\n');
  bool says(String pattern) =>
      RegExp(pattern, caseSensitive: false).hasMatch(text);

  if (says(r'access is denied|error 5\b|requires elevation')) {
    return 'Windows refused: SplitPass needs to run as administrator. Close '
        'it and open it again with "Run as administrator".';
  }
  if (says(r'windivert') && says(r'in use|error 87|error 577|error 1275')) {
    return 'The WinDivert driver is busy or blocked. Close other tools that '
        'use it (such as another GoodbyeDPI or zapret), or restart Windows.';
  }
  if (says(r'wintun|configure tun|create tun|tun interface')) {
    return "Windows wouldn't create the tunnel adapter. Close other VPN apps "
        'and try again; if it keeps happening, restart Windows.';
  }
  if (says(r'only one usage of each socket address|address already in use')) {
    return 'Another program is using a network port SplitPass needs. Close '
        'other VPN or proxy apps and try again.';
  }
  if (says(r'decode config|unmarshal|unknown field')) {
    return 'The tunnel settings were rejected. Please report this with the '
        'logs from Settings.';
  }
  return 'The connection stopped unexpectedly. Try again, or switch mode. '
      'The logs in Settings show what happened.';
}
