import 'dart:async';
import 'dart:io';

import '../../core/admin.dart';
import '../../core/paths.dart';
import '../../core/profile.dart';
import '../../core/supervisor.dart';
import '../engine.dart';

/// Runs a system command and returns its result. Swapped out in tests.
typedef CommandRunner = Future<ProcessResult> Function(
    String executable, List<String> arguments);

Future<ProcessResult> _runCommand(String executable, List<String> arguments) =>
    Process.run(systemTool(executable), arguments);

/// The full path of a Windows tool such as `sc`. The app runs as admin, so
/// it must never pick up a same-named program from a folder on PATH.
String systemTool(String name) {
  final root = Platform.environment['SystemRoot'] ?? r'C:\Windows';
  return '$root\\System32\\$name.exe';
}

/// Cloudflare's public DNS. GoodbyeDPI redirects plain DNS here so a
/// poisoned answer from the provider's resolver can't send the app astray.
const dnsV4 = '1.1.1.1';
const dnsV6 = '2606:4700:4700::1111';

/// The GoodbyeDPI command line for [profile], reading the domains from
/// [blacklistPath]. Only the listed domains are touched; everything else
/// passes through unchanged.
List<String> goodbyeDpiArguments(
  Profile profile, {
  required String blacklistPath,
  bool redirectDns = true,
}) {
  return [
    profile.strategy.flag,
    '--blacklist',
    blacklistPath,
    if (redirectDns) ...[
      '--dns-addr',
      dnsV4,
      '--dns-port',
      '53',
      '--dnsv6-addr',
      dnsV6,
      '--dnsv6-port',
      '53',
    ],
  ];
}

/// The blacklist file GoodbyeDPI reads: one domain per line. GoodbyeDPI also
/// matches subdomains, so `roblox.com` covers `www.roblox.com`.
String blacklistContents(Profile profile) =>
    profile.domains.isEmpty ? '' : '${profile.domains.join('\n')}\n';

/// Reads the `STATE` line of `sc query` output, for example `RUNNING`.
/// Returns null when the service doesn't exist.
String? serviceState(ProcessResult result) {
  final match = RegExp(r'STATE\s*:\s*\d+\s+(\w+)')
      .firstMatch(result.stdout.toString());
  return match?.group(1);
}

/// Light mode: GoodbyeDPI breaks up the TLS handshake so the provider's DPI
/// filter can't read which site is being opened. TCP only; nothing is
/// tunneled.
class GoodbyeDpiEngine implements EngineController {
  GoodbyeDpiEngine({
    String? engineFolder,
    String? dataFolder,
    CommandRunner? runCommand,
    bool Function()? elevated,
    ProcessStarter? starter,
    this.startGrace = const Duration(seconds: 2),
    this.driverUnloadWait = const Duration(seconds: 3),
  })  : engineFolder = engineFolder ?? engineDir('goodbyedpi'),
        dataFolder = dataFolder ?? appDataDir(),
        _run = runCommand ?? _runCommand,
        _elevated = elevated ?? isElevated,
        _starter = starter;

  /// Holds `goodbyedpi.exe`, `WinDivert.dll` and `WinDivert64.sys`.
  final String engineFolder;

  /// Where the blacklist file is written.
  final String dataFolder;
  final Duration startGrace;

  /// How long to wait for the WinDivert driver to unload after a stop.
  final Duration driverUnloadWait;

  final CommandRunner _run;
  final bool Function() _elevated;
  final ProcessStarter? _starter;

  final _states = StreamController<EngineState>.broadcast();
  final _log = StreamController<String>.broadcast();
  final LogBuffer _ownLog = LogBuffer(200);
  ProcessSupervisor? _supervisor;
  StreamSubscription<EngineState>? _stateSub;
  StreamSubscription<String>? _logSub;
  EngineState _current = EngineState.stopped;
  String? _failure;

  String get executable =>
      '$engineFolder${Platform.pathSeparator}goodbyedpi.exe';

  String get blacklistPath =>
      '$dataFolder${Platform.pathSeparator}blacklist.txt';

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
    _failure = null;
    _set(EngineState.starting);

    final problem = await _preflight(profile);
    if (problem != null) {
      _fail(problem);
      return;
    }

    final folder = Directory(dataFolder);
    await folder.create(recursive: true);
    await File(blacklistPath).writeAsString(blacklistContents(profile));

    await _detach();
    final supervisor = ProcessSupervisor(
      name: 'GoodbyeDPI',
      executable: executable,
      arguments: goodbyeDpiArguments(profile, blacklistPath: blacklistPath),
      // GoodbyeDPI finds WinDivert.dll and the driver next to itself only
      // when started from its own folder.
      workingDirectory: engineFolder,
      startGrace: startGrace,
      cleanupCheck: _unloadDriver,
      starter: _starter,
    );
    _supervisor = supervisor;
    _logSub = supervisor.log.listen(_forwardLog);
    _stateSub = supervisor.state.listen(_forwardState);
    await supervisor.start();
    _forwardState(supervisor.current);
  }

  @override
  Future<void> stop() async {
    final supervisor = _supervisor;
    if (supervisor == null) {
      if (_current != EngineState.stopped) {
        _failure = null;
        _set(EngineState.stopped);
      }
      return;
    }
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

  /// Everything that would make GoodbyeDPI fail, as a plain sentence.
  Future<String?> _preflight(Profile profile) async {
    if (profile.domains.isEmpty) {
      return 'Light mode needs at least one website. Turn on a preset or add '
          'a site on the Apps tab.';
    }
    if (!_elevated()) return notElevatedMessage;
    for (final name in const ['goodbyedpi.exe', 'WinDivert.dll', 'WinDivert64.sys']) {
      if (!File('$engineFolder${Platform.pathSeparator}$name').existsSync()) {
        return 'GoodbyeDPI is missing from the app folder ($name). '
            'Download SplitPass again and unzip the whole folder.';
      }
    }
    if (await _otherGoodbyeDpiRunning()) {
      return 'Another copy of GoodbyeDPI is already running, maybe installed '
          'as a Windows service. Stop it first: two of them on the same '
          'traffic break each other.';
    }
    return null;
  }

  Future<bool> _otherGoodbyeDpiRunning() async {
    final service = await _run('sc', ['query', 'GoodbyeDPI']);
    if (serviceState(service) == 'RUNNING') return true;
    final tasks = await _run('tasklist',
        ['/FI', 'IMAGENAME eq goodbyedpi.exe', '/NH', '/FO', 'CSV']);
    return tasks.stdout.toString().toLowerCase().contains('"goodbyedpi.exe"');
  }

  /// WinDivert 2.x keeps its driver loaded after GoodbyeDPI exits, until
  /// the service is stopped or Windows restarts. A loaded driver with no
  /// user filters nothing, so this tidies up but never fails the stop.
  Future<List<String>> _unloadDriver() async {
    if (await _otherGoodbyeDpiRunning()) {
      _forwardLog('WinDivert stays loaded because another GoodbyeDPI uses it');
      return const [];
    }
    if (serviceState(await _run('sc', ['query', 'WinDivert'])) != 'RUNNING') {
      return const [];
    }
    await _run('sc', ['stop', 'WinDivert']);
    final deadline = DateTime.now().add(driverUnloadWait);
    while (DateTime.now().isBefore(deadline)) {
      final state = serviceState(await _run('sc', ['query', 'WinDivert']));
      if (state != 'RUNNING' && state != 'STOP_PENDING') return const [];
      await Future<void>.delayed(const Duration(milliseconds: 250));
    }
    const note = 'The WinDivert driver is still loaded. It does nothing on '
        'its own and goes away when Windows restarts.';
    _ownLog.add(note);
    _forwardLog(note);
    return const [];
  }

  void _forwardState(EngineState state) {
    final supervisor = _supervisor;
    if (state == EngineState.failed) {
      _failure = supervisor?.failure ?? _failure;
    } else if (state != EngineState.stopping) {
      _failure = null;
    }
    _set(state);
  }

  void _forwardLog(String line) {
    if (!_log.isClosed) _log.add(line);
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
    _ownLog.add(reason);
    _forwardLog(reason);
    _set(EngineState.failed);
  }

  void _set(EngineState state) {
    if (_current == state) return;
    _current = state;
    if (!_states.isClosed) _states.add(state);
  }
}
