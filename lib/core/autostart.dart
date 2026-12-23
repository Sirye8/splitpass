import 'dart:io';

/// Runs [executable] with [arguments] and returns its exit code and output.
typedef RunCommand =
    Future<(int, String)> Function(String executable, List<String> arguments);

Future<(int, String)> _processRun(String executable, List<String> arguments) async {
  final result = await Process.run(executable, arguments);
  return (result.exitCode, '${result.stdout}${result.stderr}'.trim());
}

/// Starts SplitPass when you sign in to Windows, through a Task Scheduler
/// task that runs with highest privileges, so there is no admin prompt at
/// every sign-in. The app starts hidden in the tray (`--tray`).
class Autostart {
  Autostart({
    String? executable,
    String? user,
    RunCommand? run,
    Directory? tempDir,
  }) : executable = executable ?? Platform.resolvedExecutable,
       user = user ?? _currentUser(),
       _run = run ?? _processRun,
       _tempDir = tempDir ?? Directory.systemTemp;

  static const taskName = 'SplitPass';

  /// The argument the task starts the app with.
  static const trayArgument = '--tray';

  final String executable;
  final String user;
  final RunCommand _run;
  final Directory _tempDir;

  /// Creates or updates the task, so it also follows the app if its folder
  /// moved. Returns an error message, or null when it worked.
  Future<String?> enable() async {
    final file = File(
      '${_tempDir.path}${Platform.pathSeparator}splitpass-task-$pid.xml',
    );
    try {
      // Task Scheduler reads task XML as UTF-16.
      await file.writeAsBytes(_utf16(taskXml()));
      final (code, output) = await _run('schtasks', [
        '/Create',
        '/TN',
        taskName,
        '/XML',
        file.path,
        '/F',
      ]);
      return code == 0 ? null : _explain(output);
    } on Object catch (e) {
      return _explain('$e');
    } finally {
      try {
        await file.delete();
      } on Object {
        // Gone already; nothing to clean up.
      }
    }
  }

  /// Removes the task. Returns an error message, or null when it worked or
  /// there was no task.
  Future<String?> disable() async {
    try {
      final (code, output) = await _run('schtasks', [
        '/Delete',
        '/TN',
        taskName,
        '/F',
      ]);
      if (code == 0 || !await isEnabled()) return null;
      return _explain(output);
    } on Object catch (e) {
      return _explain('$e');
    }
  }

  Future<bool> isEnabled() async {
    try {
      final (code, _) = await _run('schtasks', ['/Query', '/TN', taskName]);
      return code == 0;
    } on Object {
      return false;
    }
  }

  /// The task: on sign-in of this user, after a short delay, run the app in
  /// the tray. Battery and run-time limits are off, so it is never skipped
  /// on a laptop or stopped after three days.
  String taskXml() {
    // Always a Windows path, also when the tests run on Linux.
    final folder =
        executable.substring(0, executable.lastIndexOf(RegExp(r'[\\/]')));
    return '''<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Starts SplitPass in the tray when you sign in.</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>${_xml(user)}</UserId>
      <Delay>PT5S</Delay>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>${_xml(user)}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>${_xml(executable)}</Command>
      <Arguments>$trayArgument</Arguments>
      <WorkingDirectory>${_xml(folder)}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
''';
  }

  static String _currentUser() {
    final env = Platform.environment;
    final name = env['USERNAME'] ?? '';
    final domain = env['USERDOMAIN'];
    return domain == null || domain.isEmpty ? name : '$domain\\$name';
  }

  static String _xml(String value) => value
      .replaceAll('&', '&amp;')
      .replaceAll('<', '&lt;')
      .replaceAll('>', '&gt;')
      .replaceAll('"', '&quot;')
      .replaceAll("'", '&apos;');

  static List<int> _utf16(String text) {
    final bytes = <int>[0xFF, 0xFE]; // little-endian byte order mark
    for (final unit in text.codeUnits) {
      bytes
        ..add(unit & 0xFF)
        ..add(unit >> 8);
    }
    return bytes;
  }

  static String _explain(String detail) {
    final reason = detail.isEmpty ? '' : ' ($detail)';
    return "Windows wouldn't set up the start-up task$reason.";
  }
}
