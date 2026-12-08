import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:splitpass/core/autostart.dart';

void main() {
  late Directory temp;
  late List<List<String>> calls;
  late String? taskFile;

  setUp(() {
    temp = Directory.systemTemp.createTempSync('autostart');
    calls = [];
    taskFile = null;
  });
  tearDown(() => temp.deleteSync(recursive: true));

  Autostart make({int code = 0, bool exists = true}) => Autostart(
        executable: r'C:\Apps\Split & Pass\splitpass.exe',
        user: r'PC\Sam',
        tempDir: temp,
        run: (exe, args) async {
          calls.add([exe, ...args]);
          final xml = args.indexOf('/XML');
          if (xml >= 0) {
            final bytes = File(args[xml + 1]).readAsBytesSync();
            // UTF-16 little-endian with a byte order mark.
            expect(bytes.take(2), [0xFF, 0xFE]);
            final units = [
              for (var i = 2; i < bytes.length; i += 2)
                bytes[i] | bytes[i + 1] << 8,
            ];
            taskFile = String.fromCharCodes(units);
          }
          if (args.first == '/Query') return (exists ? 0 : 1, '');
          return (code, code == 0 ? '' : 'ERROR: Access is denied.');
        },
      );

  test('the task runs this exe in the tray, elevated, with no limits', () {
    final xml = make().taskXml();
    expect(xml, contains('<Command>C:\\Apps\\Split &amp; Pass\\splitpass.exe</Command>'));
    expect(xml, contains('<Arguments>--tray</Arguments>'));
    expect(xml, contains('<WorkingDirectory>C:\\Apps\\Split &amp; Pass</WorkingDirectory>'));
    expect(xml, contains('<UserId>PC\\Sam</UserId>'));
    expect(xml, contains('<RunLevel>HighestAvailable</RunLevel>'));
    expect(xml, contains('<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>'));
    expect(xml, contains('<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>'));
  });

  test('enable registers the XML and cleans up the temp file', () async {
    expect(await make().enable(), isNull);
    expect(calls.single.take(4), ['schtasks', '/Create', '/TN', 'SplitPass']);
    expect(calls.single.last, '/F');
    expect(taskFile, contains('<LogonTrigger>'));
    expect(temp.listSync(), isEmpty);
  });

  test('a refusal comes back as a plain message', () async {
    final error = await make(code: 1).enable();
    expect(error, contains("Windows wouldn't set up the start-up task"));
    expect(error, contains('Access is denied'));
    expect(temp.listSync(), isEmpty);
  });

  test('disable deletes the task, and a missing task is fine', () async {
    expect(await make().disable(), isNull);
    expect(calls.first, ['schtasks', '/Delete', '/TN', 'SplitPass', '/F']);

    calls.clear();
    expect(await make(code: 1, exists: false).disable(), isNull);
    expect(await make(code: 1, exists: true).disable(), isNotNull);
  });

  test('isEnabled asks Task Scheduler', () async {
    expect(await make().isEnabled(), isTrue);
    expect(await make(exists: false).isEnabled(), isFalse);
  });
}
