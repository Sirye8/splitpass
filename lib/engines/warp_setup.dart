import '../core/profile.dart';
import '../warp/warp_client.dart';
import '../warp/warp_store.dart';
import 'engine.dart';

/// The host the WARP registration talks to. GoodbyeDPI only touches this
/// domain while it helps.
const warpApiDomain = 'cloudflareclient.com';

/// A [ThroughDpi] that runs [light] (GoodbyeDPI) just for the WARP API while
/// [action] runs, then stops it again. Used when the provider blocks the
/// WARP registration itself.
///
/// [checkFiles] runs before GoodbyeDPI does, like every other start, so the
/// pinned-hash check has no side door.
ThroughDpi warpThroughDpi(
  EngineController light, {
  DpiStrategy Function()? strategy,
  Future<String?> Function(String engine)? checkFiles,
}) =>
    <T>(Future<T> Function() action) async {
      final problem = await checkFiles?.call('goodbyedpi');
      if (problem != null) throw WarpUnreachable(problem);
      await light.start(Profile(
        mode: Mode.light,
        strategy: strategy?.call() ?? DpiStrategy.mode9,
        domains: const [warpApiDomain],
      ));
      if (light.current != EngineState.running) {
        final reason = light.failure;
        await light.stop();
        throw WarpUnreachable('GoodbyeDPI could not help: $reason');
      }
      try {
        return await action();
      } finally {
        await light.stop();
      }
    };
