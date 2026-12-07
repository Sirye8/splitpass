import 'dart:async';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:splitpass/core/supervisor.dart';
import 'package:splitpass/engines/engine.dart';

import '../support/fake_process.dart';

void main() {
  late List<FakeProcess> started;

  ProcessSupervisor supervisor({
    int maxRestarts = 3,
    CleanupCheck? cleanupCheck,
    ProcessStarter? starter,
    Duration stableAfter = const Duration(minutes: 1),
  }) {
    return ProcessSupervisor(
      name: 'Test engine',
      executable: 'engine.exe',
      maxRestarts: maxRestarts,
      startGrace: const Duration(milliseconds: 30),
      stableAfter: stableAfter,
      killTimeout: const Duration(milliseconds: 100),
      backoff: (attempt) => Duration(milliseconds: 5 * attempt),
      cleanupCheck: cleanupCheck,
      starter: starter ??
          (exe, args, {workingDirectory}) async {
            final p = FakeProcess(1000 + started.length);
            started.add(p);
            return p;
          },
    );
  }

  setUp(() => started = []);

  test('is running once the process survives the grace period', () async {
    final s = supervisor();
    final seen = <EngineState>[];
    s.state.listen(seen.add);

    await s.start();
    expect(s.current, EngineState.running);
    expect(started, hasLength(1));
    expect(seen, [EngineState.starting, EngineState.running]);
    await s.dispose();
  });

  test('keeps the output in the log buffer', () async {
    final s = supervisor();
    await s.start();
    started.single.say('hello');
    started.single.say('world');
    await Future<void>.delayed(const Duration(milliseconds: 10));
    expect(s.recentLog, containsAllInOrder(['hello', 'world']));
    await s.dispose();
  });

  test('LogBuffer keeps only the newest lines', () {
    final buffer = LogBuffer(3);
    for (var i = 0; i < 5; i++) {
      buffer.add('$i');
    }
    expect(buffer.lines, ['2', '3', '4']);
  });

  test('restarts a crashed process with backoff', () async {
    final s = supervisor();
    await s.start();
    started.single.exit(3);
    await Future<void>.delayed(const Duration(milliseconds: 1));
    expect(s.current, EngineState.starting);
    expect(s.restarts, 1);

    await s.state.firstWhere((st) => st == EngineState.running);
    expect(started, hasLength(2));
    expect(s.recentLog.join('\n'), contains('exited with code 3'));
    await s.dispose();
  });

  test('fails after the maximum number of restarts', () async {
    final s = supervisor(
      maxRestarts: 2,
      starter: (exe, args, {workingDirectory}) async {
        final p = FakeProcess(started.length);
        started.add(p);
        // Dies straight away, every time.
        Timer.run(() => p.exit(7));
        return p;
      },
    );
    await s.start();
    expect(s.current, EngineState.failed);
    expect(started, hasLength(3), reason: 'first run plus 2 restarts');
    expect(s.failure, contains('exit code 7'));
    await s.dispose();
  });

  test('the restart count resets once the process is stable', () async {
    final s = supervisor(stableAfter: const Duration(milliseconds: 20));
    await s.start();
    started.last.exit(1);
    await s.state.firstWhere((st) => st == EngineState.running);
    expect(s.restarts, 1);
    await Future<void>.delayed(const Duration(milliseconds: 40));
    expect(s.restarts, 0);
    await s.dispose();
  });

  test('fails with a plain message when the program cannot start', () async {
    final s = supervisor(
      starter: (exe, args, {workingDirectory}) async =>
          throw const ProcessException('engine.exe', [], 'The system cannot find the file specified.'),
    );
    await s.start();
    expect(s.current, EngineState.failed);
    expect(s.failure, startsWith("Couldn't start Test engine"));
    await s.dispose();
  });

  test('stop kills the process and runs the cleanup check', () async {
    var checked = false;
    final s = supervisor(cleanupCheck: () async {
      checked = true;
      return [];
    });
    await s.start();
    await s.stop();
    expect(started.single.killed, isTrue);
    expect(checked, isTrue);
    expect(s.current, EngineState.stopped);

    // A process that exits after being killed is not restarted.
    await Future<void>.delayed(const Duration(milliseconds: 30));
    expect(started, hasLength(1));
    await s.dispose();
  });

  test('stop reports leftovers as a failure', () async {
    final s = supervisor(cleanupCheck: () async => ['WinDivert is still loaded']);
    await s.start();
    await s.stop();
    expect(s.current, EngineState.failed);
    expect(s.failure, contains('WinDivert is still loaded'));
    await s.dispose();
  });

  test('stop reports a process that will not exit', () async {
    final s = supervisor();
    await s.start();
    started.single.ignoreKill = true;
    await s.stop();
    expect(s.current, EngineState.failed);
    expect(s.failure, contains('did not exit'));
    started.single.exit(0);
    await s.dispose();
  });

  test('stop during a pending restart cancels it', () async {
    final s = supervisor();
    await s.start();
    started.single.exit(1);
    await Future<void>.delayed(const Duration(milliseconds: 1));
    await s.stop();
    await Future<void>.delayed(const Duration(milliseconds: 30));
    expect(started, hasLength(1));
    expect(s.current, EngineState.stopped);
    await s.dispose();
  });

  test('can start again after a stop', () async {
    final s = supervisor();
    await s.start();
    await s.stop();
    await s.start();
    expect(s.current, EngineState.running);
    expect(started, hasLength(2));
    await s.dispose();
  });

  test('defaultBackoff doubles and caps at 30 seconds', () {
    expect(ProcessSupervisor.defaultBackoff(1), const Duration(seconds: 1));
    expect(ProcessSupervisor.defaultBackoff(2), const Duration(seconds: 2));
    expect(ProcessSupervisor.defaultBackoff(3), const Duration(seconds: 4));
    expect(ProcessSupervisor.defaultBackoff(10), const Duration(seconds: 30));
  });

  test('runs and kills a real child process', () async {
    final windows = Platform.isWindows;
    final s = ProcessSupervisor(
      name: 'Sleeper',
      executable: windows ? 'ping' : 'sleep',
      arguments: windows ? ['-n', '30', '127.0.0.1'] : ['30'],
      startGrace: const Duration(milliseconds: 300),
    );
    await s.start();
    expect(s.current, EngineState.running);
    final pid = s.pid!;
    await s.stop();
    expect(s.current, EngineState.stopped);
    expect(await _isAlive(pid), isFalse);
    await s.dispose();
  });
}

Future<bool> _isAlive(int pid) async {
  if (Platform.isWindows) {
    final result =
        await Process.run('tasklist', ['/FI', 'PID eq $pid', '/NH', '/FO', 'CSV']);
    return (result.stdout as String).contains('"$pid"');
  }
  return Directory('/proc/$pid').existsSync();
}
