import 'targets.dart';

/// Which engine runs.
enum Mode {
  /// GoodbyeDPI: gets blocked websites past DPI. TCP only, nothing tunneled.
  light,

  /// sing-box: tunnels the chosen apps and domains through WARP, UDP included.
  full,
}

/// GoodbyeDPI preset passed on its command line. Higher numbers are more
/// aggressive; `-9` works for most providers, the others are fallbacks.
enum DpiStrategy {
  mode9('-9'),
  mode7('-7'),
  mode5('-5');

  const DpiStrategy(this.flag);

  final String flag;
}

/// Everything an engine needs to start, built from the settings and the
/// enabled targets. Immutable, so an engine can't be changed under its feet.
class Profile {
  Profile({
    required this.mode,
    this.strategy = DpiStrategy.mode9,
    Iterable<String> processes = const [],
    Iterable<String> domains = const [],
    this.endpoint,
  })  : processes = List.unmodifiable(processes),
        domains = List.unmodifiable(domains);

  /// Merges the [targets] into one profile, dropping duplicates. The lists
  /// are sorted so the same targets always produce the same engine config.
  factory Profile.fromTargets({
    required Mode mode,
    required Iterable<Target> targets,
    DpiStrategy strategy = DpiStrategy.mode9,
    WarpEndpoint? endpoint,
  }) {
    final processes = <String>{};
    final domains = <String>{};
    for (final target in targets) {
      processes.addAll(target.processes);
      domains.addAll(target.domains);
    }
    return Profile(
      mode: mode,
      strategy: strategy,
      processes: processes.toList()..sort(),
      domains: domains.toList()..sort(),
      endpoint: endpoint,
    );
  }

  final Mode mode;
  final DpiStrategy strategy;
  final List<String> processes;
  final List<String> domains;

  /// Full mode only: the WARP endpoint to try first. Null means start at the
  /// top of [warpEndpoints].
  final WarpEndpoint? endpoint;

  /// True when there is nothing for the mode to act on.
  bool get isEmpty =>
      mode == Mode.light ? domains.isEmpty : processes.isEmpty && domains.isEmpty;
}
