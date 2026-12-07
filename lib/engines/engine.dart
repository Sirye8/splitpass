import 'dart:async';

import '../core/profile.dart';

enum EngineState { stopped, starting, running, stopping, failed }

/// One engine (GoodbyeDPI or sing-box) as the UI sees it.
///
/// This interface is frozen: the light and full mode engines and the UI are
/// built against it in parallel.
abstract class EngineController {
  /// The state right now.
  EngineState get current;

  /// Every state change, starting with the next one.
  Stream<EngineState> get state;

  /// The engine's output, one line at a time.
  Stream<String> get log;

  /// The last lines of output, oldest first, for the logs sheet.
  List<String> get recentLog;

  /// Why the engine is in [EngineState.failed], in plain words. Null otherwise.
  String? get failure;

  /// Starts the engine for [profile]. Completes once it is running or has
  /// failed; check [current] afterwards. Does nothing if already running.
  Future<void> start(Profile profile);

  /// Stops the engine and checks that nothing was left behind. Completes once
  /// it is stopped or has failed.
  Future<void> stop();

  /// Stops the engine and releases its streams.
  Future<void> dispose();
}

/// An engine that pretends, for the UI and widget tests. Every state can be
/// reached: [start] fails when [failWith] is set, and [crash] simulates the
/// engine dying while running.
class FakeEngineController implements EngineController {
  FakeEngineController({
    this.startDelay = const Duration(milliseconds: 800),
    this.stopDelay = const Duration(milliseconds: 300),
  });

  final Duration startDelay;
  final Duration stopDelay;

  /// When set, the next [start] ends in [EngineState.failed] with this message.
  String? failWith;

  final _state = StreamController<EngineState>.broadcast();
  final _log = StreamController<String>.broadcast();
  final _recent = <String>[];
  EngineState _current = EngineState.stopped;
  String? _failure;

  @override
  EngineState get current => _current;

  @override
  Stream<EngineState> get state => _state.stream;

  @override
  Stream<String> get log => _log.stream;

  @override
  List<String> get recentLog => List.unmodifiable(_recent);

  @override
  String? get failure => _failure;

  @override
  Future<void> start(Profile profile) async {
    if (_current == EngineState.running || _current == EngineState.starting) {
      return;
    }
    _failure = null;
    _set(EngineState.starting);
    _write('fake ${profile.mode.name} engine starting');
    await Future<void>.delayed(startDelay);
    if (_current != EngineState.starting) return;
    final reason = failWith;
    if (reason != null) {
      _fail(reason);
    } else {
      _write('fake engine running');
      _set(EngineState.running);
    }
  }

  @override
  Future<void> stop() async {
    if (_current == EngineState.stopped) return;
    _set(EngineState.stopping);
    await Future<void>.delayed(stopDelay);
    _failure = null;
    _write('fake engine stopped');
    _set(EngineState.stopped);
  }

  /// Simulates the engine dying on its own.
  void crash([String reason = 'The engine stopped unexpectedly.']) {
    if (_current == EngineState.running) _fail(reason);
  }

  @override
  Future<void> dispose() async {
    await _state.close();
    await _log.close();
  }

  void _fail(String reason) {
    _failure = reason;
    _write(reason);
    _set(EngineState.failed);
  }

  void _set(EngineState state) {
    _current = state;
    if (!_state.isClosed) _state.add(state);
  }

  void _write(String line) {
    _recent.add(line);
    if (_recent.length > 200) _recent.removeAt(0);
    if (!_log.isClosed) _log.add(line);
  }
}
