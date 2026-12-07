import 'package:flutter_test/flutter_test.dart';
import 'package:splitpass/core/profile.dart';
import 'package:splitpass/engines/engine.dart';

void main() {
  final profile = Profile(mode: Mode.light, domains: ['example.com']);

  FakeEngineController fake() => FakeEngineController(
      startDelay: const Duration(milliseconds: 5),
      stopDelay: const Duration(milliseconds: 5));

  test('goes stopped, starting, running, stopping, stopped', () async {
    final engine = fake();
    final seen = <EngineState>[];
    engine.state.listen(seen.add);

    await engine.start(profile);
    expect(engine.current, EngineState.running);
    await engine.stop();
    expect(engine.current, EngineState.stopped);
    await Future<void>.delayed(Duration.zero);

    expect(seen, [
      EngineState.starting,
      EngineState.running,
      EngineState.stopping,
      EngineState.stopped,
    ]);
    expect(engine.recentLog, isNotEmpty);
    await engine.dispose();
  });

  test('fails on start when told to, with a reason', () async {
    final engine = fake()..failWith = 'No network';
    await engine.start(profile);
    expect(engine.current, EngineState.failed);
    expect(engine.failure, 'No network');
    await engine.stop();
    expect(engine.failure, isNull);
    await engine.dispose();
  });

  test('crash moves a running engine to failed', () async {
    final engine = fake();
    await engine.start(profile);
    engine.crash('Gone');
    expect(engine.current, EngineState.failed);
    expect(engine.failure, 'Gone');
    await engine.dispose();
  });
}
