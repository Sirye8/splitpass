import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:splitpass/core/admin.dart';
import 'package:splitpass/core/profile.dart';
import 'package:splitpass/engines/dpi/goodbyedpi_engine.dart';
import 'package:splitpass/engines/engine.dart';

import '../support/fake_process.dart';

ProcessResult _result(String stdout) => ProcessResult(0, 0, stdout, '');

const _running = '''
SERVICE_NAME: WinDivert
        TYPE               : 1  KERNEL_DRIVER
        STATE              : 4  RUNNING
''';
const _stopped = '''
SERVICE_NAME: WinDivert
        TYPE               : 1  KERNEL_DRIVER
        STATE              : 1  STOPPED
''';
const _noService =
    '[SC] EnumQueryServicesStatus:OpenService FAILED 1060:\n\nThe specified service does not exist as an installed service.';

void main() {
  final profile = Profile(
    mode: Mode.light,
    strategy: DpiStrategy.mode7,
    domains: ['discord.com', 'roblox.com'],
  );

  group('arguments', () {
    test('strategy, blacklist and DNS redirect', () {
      expect(
        goodbyeDpiArguments(profile, blacklistPath: r'C:\d\blacklist.txt'),
        [
          '-7',
          '--blacklist',
          r'C:\d\blacklist.txt',
          '--dns-addr',
          '1.1.1.1',
          '--dns-port',
          '53',
          '--dnsv6-addr',
          '2606:4700:4700::1111',
          '--dnsv6-port',
          '53',
        ],
      );
    });

    test('DNS redirect can be left out', () {
      expect(
        goodbyeDpiArguments(profile, blacklistPath: 'b', redirectDns: false),
        ['-7', '--blacklist', 'b'],
      );
    });

    test('blacklist has one domain per line', () {
      expect(blacklistContents(profile), 'discord.com\nroblox.com\n');
      expect(blacklistContents(Profile(mode: Mode.light)), '');
    });
  });

  test('system tools are called by full path, never through PATH', () {
    expect(systemTool('sc'), endsWith(r'\System32\sc.exe'));
    expect(systemTool('sc'), isNot(startsWith('sc')));
  });

  test('serviceState reads sc query output', () {
    expect(serviceState(_result(_running)), 'RUNNING');
    expect(serviceState(_result(_stopped)), 'STOPPED');
    expect(serviceState(_result(_noService)), isNull);
  });

  group('engine', () {
    late Directory temp;
    late String engineFolder;
    late List<FakeProcess> started;
    late List<String> startedArgs;
    late String winDivertState;
    late bool serviceRunning;
    late String tasklist;
    late List<List<String>> scCalls;
    late bool stopUnloads;

    GoodbyeDpiEngine engine({bool elevated = true}) => GoodbyeDpiEngine(
          engineFolder: engineFolder,
          dataFolder: '${temp.path}/data',
          elevated: () => elevated,
          startGrace: const Duration(milliseconds: 20),
          driverUnloadWait: const Duration(milliseconds: 50),
          runCommand: (exe, args) async {
            if (exe == 'sc' && args.last == 'WinDivert') {
              scCalls.add(args);
              if (args.first == 'stop' && stopUnloads) {
                winDivertState = _stopped;
              }
              return _result(winDivertState);
            }
            if (exe == 'sc') {
              return _result(serviceRunning ? _running : _noService);
            }
            return _result(tasklist);
          },
          starter: (exe, args, {workingDirectory}) async {
            expect(workingDirectory, engineFolder);
            startedArgs = args;
            final p = FakeProcess(42);
            started.add(p);
            return p;
          },
        );

    setUp(() {
      temp = Directory.systemTemp.createTempSync('splitpass_gdpi_');
      engineFolder = '${temp.path}/engine';
      Directory(engineFolder).createSync();
      for (final f in ['goodbyedpi.exe', 'WinDivert.dll', 'WinDivert64.sys']) {
        File('$engineFolder/$f').writeAsStringSync('x');
      }
      started = [];
      startedArgs = [];
      winDivertState = _stopped;
      serviceRunning = false;
      stopUnloads = true;
      scCalls = [];
      tasklist = 'INFO: No tasks are running which match the specified criteria.';
    });
    tearDown(() => temp.deleteSync(recursive: true));

    test('starts GoodbyeDPI with the blacklist written', () async {
      final e = engine();
      await e.start(profile);
      expect(e.current, EngineState.running);
      expect(started, hasLength(1));
      expect(startedArgs.first, '-7');
      expect(File(e.blacklistPath).readAsStringSync(),
          'discord.com\nroblox.com\n');
      await e.dispose();
    });

    test('stops cleanly when the driver unloads', () async {
      final e = engine();
      await e.start(profile);
      await e.stop();
      expect(started.single.killed, isTrue);
      expect(e.current, EngineState.stopped);
      expect(e.failure, isNull);
      await e.dispose();
    });

    test('unloads a driver that stays loaded after the stop', () async {
      final e = engine();
      await e.start(profile);
      winDivertState = _running;
      await e.stop();
      expect(e.current, EngineState.stopped);
      expect(e.failure, isNull);
      expect(scCalls, anyElement(equals(['stop', 'WinDivert'])));
      await e.dispose();
    });

    test('a driver that refuses to unload is logged, not an error', () async {
      final e = engine();
      await e.start(profile);
      winDivertState = _running;
      stopUnloads = false;
      await e.stop();
      expect(e.current, EngineState.stopped);
      expect(e.failure, isNull);
      expect(e.recentLog.join(' '),
          contains('WinDivert driver is still loaded'));
      await e.dispose();
    });

    test('a driver kept by another GoodbyeDPI is not a leftover', () async {
      final e = engine();
      await e.start(profile);
      winDivertState = _running;
      serviceRunning = true;
      await e.stop();
      expect(e.current, EngineState.stopped);
      expect(scCalls, isNot(anyElement(equals(['stop', 'WinDivert']))));
      await e.dispose();
    });

    test('needs at least one website', () async {
      final e = engine();
      await e.start(Profile(mode: Mode.light, processes: ['a.exe']));
      expect(e.current, EngineState.failed);
      expect(e.failure, contains('at least one website'));
      expect(started, isEmpty);
      await e.dispose();
    });

    test('needs admin rights', () async {
      final e = engine(elevated: false);
      await e.start(profile);
      expect(e.failure, notElevatedMessage);
      await e.dispose();
    });

    test('says which engine file is missing', () async {
      File('$engineFolder/WinDivert64.sys').deleteSync();
      final e = engine();
      await e.start(profile);
      expect(e.failure, contains('WinDivert64.sys'));
      await e.dispose();
    });

    test('refuses to run next to another GoodbyeDPI', () async {
      tasklist = '"goodbyedpi.exe","1234","Services","0","5,000 K"';
      final e = engine();
      await e.start(profile);
      expect(e.current, EngineState.failed);
      expect(e.failure, contains('Another copy of GoodbyeDPI'));
      await e.dispose();
    });

    test('stop after a failed start returns to stopped', () async {
      final e = engine(elevated: false);
      await e.start(profile);
      await e.stop();
      expect(e.current, EngineState.stopped);
      expect(e.failure, isNull);
      await e.dispose();
    });
  });
}
