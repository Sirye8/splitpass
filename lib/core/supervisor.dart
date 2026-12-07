import 'dart:async';
import 'dart:collection';
import 'dart:convert';
import 'dart:io';

import '../engines/engine.dart';

/// Starts a process. Swapped out in tests.
typedef ProcessStarter = Future<Process> Function(
  String executable,
  List<String> arguments, {
  String? workingDirectory,
});

/// Looks for anything an engine left behind after it was killed (a driver
/// still loaded, a network adapter still up). Returns a plain description of
/// each leftover, or an empty list when everything is clean.
typedef CleanupCheck = Future<List<String>> Function();

Future<Process> _startProcess(
  String executable,
  List<String> arguments, {
  String? workingDirectory,
}) =>
    Process.start(executable, arguments, workingDirectory: workingDirectory);

/// The last [capacity] lines of output.
class LogBuffer {
  LogBuffer([this.capacity = 2000]);

  final int capacity;
  final _lines = ListQueue<String>();

  void add(String line) {
    _lines.addLast(line);
    while (_lines.length > capacity) {
      _lines.removeFirst();
    }
  }

  List<String> get lines => List.unmodifiable(_lines);
}

/// Runs one long-lived child process and keeps it alive.
///
/// - Output goes to a [LogBuffer] and the [log] stream.
/// - The process counts as running once it has stayed up for [startGrace].
/// - If it exits on its own, it is restarted after [backoff], at most
///   [maxRestarts] times in a row. Staying up for [stableAfter] resets the
///   count. After that it is [EngineState.failed].
/// - [stop] kills it (TerminateProcess on Windows; Dart can't send Ctrl-Break
///   from a GUI app) and then runs [cleanupCheck].
///
/// If the app itself dies, the Job Object set up in `windows/runner/main.cpp`
/// takes the child with it.
class ProcessSupervisor {
  ProcessSupervisor({
    required this.name,
    required this.executable,
    this.arguments = const [],
    this.workingDirectory,
    this.maxRestarts = 3,
    this.startGrace = const Duration(seconds: 2),
    this.stableAfter = const Duration(minutes: 1),
    this.killTimeout = const Duration(seconds: 5),
    Duration Function(int attempt)? backoff,
    this.cleanupCheck,
    ProcessStarter? starter,
    int logCapacity = 2000,
  })  : backoff = backoff ?? defaultBackoff,
        _starter = starter ?? _startProcess,
        _buffer = LogBuffer(logCapacity);

  /// Shown to the user, for example "GoodbyeDPI".
  final String name;
  final String executable;
  final List<String> arguments;
  final String? workingDirectory;
  final int maxRestarts;
  final Duration startGrace;
  final Duration stableAfter;
  final Duration killTimeout;
  final Duration Function(int attempt) backoff;
  final CleanupCheck? cleanupCheck;

  final ProcessStarter _starter;
  final LogBuffer _buffer;
  final _states = StreamController<EngineState>.broadcast();
  final _log = StreamController<String>.broadcast();

  EngineState _current = EngineState.stopped;
  String? _failure;
  Process? _process;
  int _generation = 0;
  int _restarts = 0;
  bool _stopRequested = false;
  Timer? _restartTimer;
  Timer? _stableTimer;

  /// 1 s, 2 s, 4 s, ... capped at 30 s.
  static Duration defaultBackoff(int attempt) =>
      Duration(seconds: (1 << (attempt - 1).clamp(0, 5)).clamp(1, 30));

  EngineState get current => _current;
  Stream<EngineState> get state => _states.stream;
  Stream<String> get log => _log.stream;
  List<String> get recentLog => _buffer.lines;
  String? get failure => _failure;

  /// How many times the process was restarted since it was last stable.
  int get restarts => _restarts;

  /// The running process id, for diagnostics.
  int? get pid => _process?.pid;

  /// Starts the process. Completes once it is running, or has failed.
  Future<void> start() async {
    if (_current == EngineState.starting || _current == EngineState.running) {
      return;
    }
    if (_current == EngineState.stopping) {
      await _until(const {EngineState.stopped, EngineState.failed});
    }
    _stopRequested = false;
    _restarts = 0;
    _failure = null;
    _set(EngineState.starting);
    final settled = _until(const {
      EngineState.running,
      EngineState.failed,
      EngineState.stopped,
    });
    unawaited(_launch());
    await settled;
  }

  /// Kills the process and checks what it left behind. Completes once it is
  /// stopped, or failed because something was left behind.
  Future<void> stop() async {
    if (_current == EngineState.stopped) return;
    if (_current == EngineState.stopping) {
      await _until(const {EngineState.stopped, EngineState.failed});
      return;
    }
    _stopRequested = true;
    _restartTimer?.cancel();
    _stableTimer?.cancel();
    _generation++;
    _set(EngineState.stopping);

    final leftovers = <String>[];
    final process = _process;
    _process = null;
    if (process != null) {
      process.kill();
      try {
        await process.exitCode.timeout(killTimeout);
      } on TimeoutException {
        leftovers.add('$name (process ${process.pid}) did not exit');
      }
    }
    final check = cleanupCheck;
    if (check != null) {
      try {
        leftovers.addAll(await check());
      } on Object catch (e) {
        leftovers.add('the cleanup check failed: $e');
      }
    }

    if (leftovers.isEmpty) {
      _write('$name stopped');
      _set(EngineState.stopped);
    } else {
      _fail('$name was stopped, but something was left behind: '
          '${leftovers.join('; ')}.');
    }
  }

  /// Stops the process and closes the streams.
  Future<void> dispose() async {
    await stop();
    await _states.close();
    await _log.close();
  }

  Future<void> _launch() async {
    final generation = ++_generation;
    _write('Starting $name');
    final Process process;
    try {
      process = await _starter(
        executable,
        arguments,
        workingDirectory: workingDirectory,
      );
    } on ProcessException catch (e) {
      if (generation == _generation) {
        _fail("Couldn't start $name: ${e.message.trim()}");
      }
      return;
    }
    if (generation != _generation || _stopRequested) {
      // stop() ran while the process was starting.
      process.kill();
      return;
    }
    _process = process;
    _pipe(process.stdout);
    _pipe(process.stderr);
    final exited = process.exitCode;
    unawaited(exited.then((code) => _onExit(generation, code)));

    final exitedEarly = await Future.any([
      exited.then((_) => true),
      Future<bool>.delayed(startGrace, () => false),
    ]);
    if (exitedEarly || generation != _generation || _stopRequested) return;
    _set(EngineState.running);
    _stableTimer = Timer(stableAfter, () => _restarts = 0);
  }

  void _onExit(int generation, int code) {
    if (generation != _generation || _stopRequested) return;
    _process = null;
    _stableTimer?.cancel();
    _write('$name exited with code $code');
    if (_restarts >= maxRestarts) {
      _fail('$name keeps stopping (exit code $code). '
          'It was restarted $maxRestarts times and did not recover.');
      return;
    }
    _restarts++;
    final delay = backoff(_restarts);
    _write('Restarting $name in ${delay.inMilliseconds} ms '
        '(attempt $_restarts of $maxRestarts)');
    _set(EngineState.starting);
    _restartTimer = Timer(delay, () {
      if (!_stopRequested) unawaited(_launch());
    });
  }

  void _pipe(Stream<List<int>> stream) {
    stream
        .transform(const Utf8Decoder(allowMalformed: true))
        .transform(const LineSplitter())
        .listen(_write, onError: (Object _) {});
  }

  Future<void> _until(Set<EngineState> states) async {
    if (states.contains(_current)) return;
    await state.firstWhere(states.contains);
  }

  void _fail(String reason) {
    _failure = reason;
    _write(reason);
    _set(EngineState.failed);
  }

  void _set(EngineState state) {
    if (_current == state) return;
    _current = state;
    if (!_states.isClosed) _states.add(state);
  }

  void _write(String line) {
    _buffer.add(line);
    if (!_log.isClosed) _log.add(line);
  }
}
