import 'dart:async';
import 'dart:convert';
import 'dart:io';

/// A process the test controls: it exits when told to or when killed.
class FakeProcess implements Process {
  FakeProcess(this.pid);

  @override
  final int pid;
  final _stdout = StreamController<List<int>>();
  final _stderr = StreamController<List<int>>();
  final _exit = Completer<int>();
  bool killed = false;

  /// When true, kill() is ignored, like a process that hangs.
  bool ignoreKill = false;

  void say(String line) => _stdout.add(utf8.encode('$line\n'));

  void exit(int code) {
    if (_exit.isCompleted) return;
    _exit.complete(code);
    _stdout.close();
    _stderr.close();
  }

  @override
  bool kill([ProcessSignal signal = ProcessSignal.sigterm]) {
    killed = true;
    if (!ignoreKill) exit(1);
    return true;
  }

  @override
  Future<int> get exitCode => _exit.future;

  @override
  Stream<List<int>> get stdout => _stdout.stream;

  @override
  Stream<List<int>> get stderr => _stderr.stream;

  @override
  IOSink get stdin => IOSink(StreamController<List<int>>().sink);
}
