import 'dart:async';
import 'dart:io';

import 'package:http/http.dart' as http;

import '../../core/admin.dart';
import '../../core/paths.dart' show engineDir;
import '../../core/profile.dart';
import '../../core/supervisor.dart';
import '../../core/targets.dart';
import '../../warp/warp_client.dart';
import '../../warp/warp_identity.dart';
import '../engine.dart';
import 'singbox_config.dart';

/// Hands over the WARP identity, registering one first if needed.
typedef IdentitySource = Future<WarpIdentity> Function();

/// Fetches [url] and returns the body. Throws on any failure. Swapped out in
/// tests.
typedef TraceFetch = Future<String> Function(Uri url, Duration timeout);

/// True while the SplitPass TUN adapter exists. Swapped out in tests.
typedef AdapterProbe = Future<bool> Function();

Future<String> _fetchTrace(Uri url, Duration timeout) async {
  final response = await http.get(url).timeout(timeout);
  if (response.statusCode != 200) {
    throw HttpException('trace answered ${response.statusCode}', uri: url);
  }
  return response.body;
}

Future<Process> _startProcess(
  String executable,
  List<String> arguments, {
  String? workingDirectory,
}) =>
    Process.start(executable, arguments, workingDirectory: workingDirectory);

/// Wraps [start] so every launch (restarts included) gets [config] on stdin.
/// The config holds the WireGuard private key, so it never touches disk.
ProcessStarter configOnStdin(ProcessStarter start, String config) =>
    (executable, arguments, {workingDirectory}) async {
      final process =
          await start(executable, arguments, workingDirectory: workingDirectory);
      try {
        process.stdin.write(config);
        await process.stdin.flush();
        await process.stdin.close();
      } on IOException {
        // sing-box already exited; the supervisor sees that and reports it.
      }
      return process;
    };

Future<bool> _systemHasAdapter() async {
  final interfaces = await NetworkInterface.list(
    includeLoopback: false,
    includeLinkLocal: true,
  );
  return interfaces.any((i) => i.name == tunName);
}

/// The endpoints to try, in order: the remembered one first, then the rest
/// of [warpEndpoints] without repeats.
List<WarpEndpoint> endpointOrder(WarpEndpoint? preferred) => [
      ?preferred,
      ...warpEndpoints.where((e) => e != preferred),
    ];

/// Full mode: sing-box runs a TUN adapter and sends the profile's programs
/// and domains through Cloudflare WARP, UDP included, so games and voice
/// work. Everything else goes out directly.
///
/// The engine only reports [EngineState.running] once a request through the
/// tunnel comes back with `warp=on`. If an endpoint never gets there, it
/// tries the next one, and reports the one that worked to [onEndpoint].
class SingBoxEngine implements EngineController {
  SingBoxEngine({
    required IdentitySource identity,
    this.onEndpoint,
    String? engineFolder,
    bool Function()? elevated,
    ProcessStarter? starter,
    TraceFetch? fetchTrace,
    AdapterProbe? adapterPresent,
    this.startGrace = const Duration(seconds: 2),
    this.healthTimeout = const Duration(seconds: 8),
    this.healthEvery = const Duration(seconds: 1),
    this.adapterRemoveWait = const Duration(seconds: 3),
  })  : _identity = identity,
        engineFolder = engineFolder ?? engineDir('sing-box'),
        _elevated = elevated ?? isElevated,
        _starter = starter ?? _startProcess,
        _fetch = fetchTrace ?? _fetchTrace,
        _adapterPresent = adapterPresent ?? _systemHasAdapter;

  /// Called with the endpoint that passed the health check, so the settings
  /// can remember it for next time.
  final void Function(WarpEndpoint endpoint)? onEndpoint;

  /// Holds `sing-box.exe`.
  final String engineFolder;

  final Duration startGrace;

  /// How long one endpoint gets to show `warp=on`.
  final Duration healthTimeout;
  final Duration healthEvery;

  /// How long to wait for the adapter to disappear after a stop.
  final Duration adapterRemoveWait;

  final IdentitySource _identity;
  final bool Function() _elevated;
  final ProcessStarter _starter;
  final TraceFetch _fetch;
  final AdapterProbe _adapterPresent;

  final _states = StreamController<EngineState>.broadcast();
  final _log = StreamController<String>.broadcast();
  final LogBuffer _ownLog = LogBuffer(200);
  ProcessSupervisor? _supervisor;
  StreamSubscription<EngineState>? _stateSub;
  StreamSubscription<String>? _logSub;
  EngineState _current = EngineState.stopped;
  String? _failure;
  WarpEndpoint? _endpoint;

  /// Bumped by every start and stop, so a start that is still checking
  /// endpoints notices it was cancelled.
  int _generation = 0;

  /// True while start() is still choosing an endpoint: the supervisor's own
  /// "running" doesn't count until the health check passes.
  bool _checking = false;

  String get executable =>
      '$engineFolder${Platform.pathSeparator}sing-box.exe';

  /// The endpoint in use, once connected.
  WarpEndpoint? get endpoint => _endpoint;

  @override
  EngineState get current => _current;

  @override
  Stream<EngineState> get state => _states.stream;

  @override
  Stream<String> get log => _log.stream;

  @override
  List<String> get recentLog => [
        ..._ownLog.lines,
        ...?_supervisor?.recentLog,
      ];

  @override
  String? get failure => _failure;

  @override
  Future<void> start(Profile profile) async {
    if (_current == EngineState.starting || _current == EngineState.running) {
      return;
    }
    final generation = ++_generation;
    _failure = null;
    _endpoint = null;
    _set(EngineState.starting);

    final problem = _preflight(profile);
    if (problem != null) return _fail(problem);

    final WarpIdentity identity;
    try {
      identity = await _identity();
    } on WarpUnreachable {
      return _fail("Couldn't reach Cloudflare to set up WARP. Check that "
          "you're online, or switch to light mode.");
    } on WarpRejected catch (e) {
      return _fail('Cloudflare refused to set up WARP (${e.message}). Try '
          'again later, or switch to light mode.');
    } on FormatException {
      return _fail('The saved WARP setup is damaged. Try again: a new one '
          'will be made.');
    }
    if (generation != _generation) return;

    _checking = true;
    try {
      for (final endpoint in endpointOrder(profile.endpoint)) {
        if (generation != _generation) return;
        _note('Trying WARP endpoint $endpoint');
        final ok = await _tryEndpoint(profile, identity, endpoint, generation);
        if (generation != _generation) return;
        if (ok) {
          _endpoint = endpoint;
          onEndpoint?.call(endpoint);
          _note('Connected through $endpoint');
          _checking = false;
          _forwardState(_supervisor?.current ?? EngineState.failed);
          return;
        }
        if (_current == EngineState.failed) return; // sing-box itself failed
      }
      await _shutDown();
      _fail('None of the WARP endpoints answered. Your network may block '
          'WARP. Try light mode, or try again on another network.');
    } finally {
      if (generation == _generation) _checking = false;
    }
  }

  /// Runs sing-box against [endpoint] and waits for `warp=on`. Returns false
  /// (with sing-box stopped) when the endpoint doesn't work.
  Future<bool> _tryEndpoint(
    Profile profile,
    WarpIdentity identity,
    WarpEndpoint endpoint,
    int generation,
  ) async {
    await _shutDown();
    // A stop may have come in while the last sing-box was shutting down.
    if (generation != _generation) return false;
    final config = singBoxConfigJson(
        profile: profile, identity: identity, endpoint: endpoint);
    final supervisor = ProcessSupervisor(
      name: 'sing-box',
      executable: executable,
      arguments: const ['run', '-c', 'stdin', '--disable-color'],
      // Its own folder, not a user-writable one: it runs as administrator.
      workingDirectory: engineFolder,
      startGrace: startGrace,
      cleanupCheck: _adapterLeftovers,
      starter: configOnStdin(_starter, config),
    );
    _supervisor = supervisor;
    _logSub = supervisor.log.listen(_forwardLog);
    _stateSub = supervisor.state.listen(_forwardState);
    await supervisor.start();
    if (generation != _generation) {
      // Stopped meanwhile: stop() may not have seen this sing-box yet.
      await _abandon(supervisor);
      return false;
    }
    if (supervisor.current != EngineState.running) {
      // sing-box wouldn't stay up: a bad config, a missing driver or a
      // clash with another VPN. Another endpoint won't fix that.
      _fail(supervisor.failure ?? 'sing-box stopped while starting.');
      return false;
    }

    final deadline = DateTime.now().add(healthTimeout);
    while (generation == _generation &&
        supervisor.current == EngineState.running) {
      try {
        final left = deadline.difference(DateTime.now());
        final body = await _fetch(Uri.parse(traceUrl),
            left > healthEvery ? left : healthEvery);
        if (traceSaysWarp(body)) return true;
      } catch (_) {
        // Not through yet; try again until the deadline.
      }
      if (!DateTime.now().isBefore(deadline)) break;
      await Future<void>.delayed(healthEvery);
    }
    if (generation != _generation) {
      await _abandon(supervisor);
      return false;
    }
    _note('WARP endpoint $endpoint did not answer');
    return false;
  }

  /// Stops a sing-box that a cancelled start left behind, and forgets it
  /// only if a newer start hasn't replaced it already.
  Future<void> _abandon(ProcessSupervisor supervisor) async {
    if (identical(_supervisor, supervisor)) {
      await _stateSub?.cancel();
      _stateSub = null;
    }
    await supervisor.stop();
    if (identical(_supervisor, supervisor)) {
      await _detach();
    } else {
      await supervisor.dispose();
    }
  }

  @override
  Future<void> stop() async {
    _generation++;
    _checking = false;
    final supervisor = _supervisor;
    if (supervisor == null) {
      if (_current != EngineState.stopped) {
        _failure = null;
        _set(EngineState.stopped);
      }
      return;
    }
    _set(EngineState.stopping);
    await supervisor.stop();
    _forwardState(supervisor.current);
  }

  @override
  Future<void> dispose() async {
    await stop();
    await _detach();
    await _states.close();
    await _log.close();
  }

  String? _preflight(Profile profile) {
    if (profile.isEmpty) {
      return 'Full mode needs at least one app or website. Turn on a preset '
          'or add your own on the Apps tab.';
    }
    if (!_elevated()) return notElevatedMessage;
    if (!File(executable).existsSync()) {
      return 'sing-box is missing from the app folder. Download SplitPass '
          'again and unzip the whole folder.';
    }
    return null;
  }

  /// Stops and forgets the current sing-box, if any, without changing the
  /// engine's own state.
  Future<void> _shutDown() async {
    final supervisor = _supervisor;
    if (supervisor == null) return;
    await _stateSub?.cancel();
    _stateSub = null;
    await supervisor.stop();
    await _detach();
  }

  /// The adapter goes away by itself when sing-box exits. If it is still
  /// there after [adapterRemoveWait], it was left behind.
  Future<List<String>> _adapterLeftovers() async {
    final deadline = DateTime.now().add(adapterRemoveWait);
    while (await _adapterPresent()) {
      if (DateTime.now().isAfter(deadline)) {
        return const [
          'the SplitPass network adapter is still there. Restarting Windows '
              'removes it',
        ];
      }
      await Future<void>.delayed(const Duration(milliseconds: 250));
    }
    return const [];
  }

  void _forwardState(EngineState state) {
    if (_checking) {
      // Mid-check, only a failure of sing-box itself matters; "running"
      // waits for the health check.
      if (state == EngineState.failed) {
        _failure = _supervisor?.failure ?? _failure;
      }
      return;
    }
    if (state == EngineState.failed) {
      _failure = _supervisor?.failure ?? _failure;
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
    _forwardLog(line);
  }

  Future<void> _detach() async {
    await _stateSub?.cancel();
    await _logSub?.cancel();
    _stateSub = null;
    _logSub = null;
    final old = _supervisor;
    _supervisor = null;
    if (old != null) await old.dispose();
  }

  void _fail(String reason) {
    _failure = reason;
    _note(reason);
    _set(EngineState.failed);
  }

  void _set(EngineState state) {
    if (_current == state) return;
    _current = state;
    if (!_states.isClosed) _states.add(state);
  }
}
