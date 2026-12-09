import 'dart:async';
import 'dart:io';

import 'package:http/http.dart' as http;

import '../core/profile.dart';
import '../core/targets.dart';
import 'tunnel/singbox_config.dart';

/// How one check went.
enum CheckStatus { ok, warn, fail }

/// One line of the Check sheet.
class CheckResult {
  const CheckResult(this.status, this.title, this.detail);

  final CheckStatus status;
  final String title;
  final String detail;

  @override
  String toString() => '${status.name}: $title ($detail)';
}

typedef HostLookup = Future<List<InternetAddress>> Function(String host);

/// Fetches [url] and returns the status code and body. Throws when there is
/// no answer.
typedef WebGet = Future<(int, String)> Function(Uri url, Duration timeout);

/// Windows' own connection probe. It is on no preset, so it shows whether
/// everything that isn't picked still works while connected.
final everydayUrl = Uri.http('www.msftconnecttest.com', '/connecttest.txt');

Future<(int, String)> _webGet(Uri url, Duration timeout) async {
  final response = await http.get(url).timeout(timeout);
  return (response.statusCode, response.body);
}

/// The Check button: does each picked site resolve and answer, and does the
/// tunnel really go through WARP? Every result is a plain sentence.
class Diagnostics {
  Diagnostics({
    HostLookup? lookup,
    WebGet? get,
    this.timeout = const Duration(seconds: 6),
    this.maxSites = 4,
  })  : _lookup = lookup ?? InternetAddress.lookup,
        _get = get ?? _webGet;

  final HostLookup _lookup;
  final WebGet _get;
  final Duration timeout;

  /// Sites checked at most, so a long list doesn't keep the sheet waiting.
  final int maxSites;

  String? _home;

  /// The country the PC's own connection shows, learned while not connected.
  String? get homeLocation => _home;

  /// Remembers where the plain connection comes out, for the region hint.
  /// Call it while nothing is tunneled; the answer is dropped unless
  /// [stillPlain] says nothing got tunneled meanwhile. Failures are ignored.
  Future<void> learnHome({bool Function()? stillPlain}) async {
    try {
      final (status, body) = await _get(Uri.parse(traceUrl), timeout);
      if (stillPlain != null && !stillPlain()) return;
      if (status == 200) _home = traceLocation(body) ?? _home;
    } catch (_) {
      // Cloudflare may be blocked too; the hint is skipped then.
    }
  }

  Future<List<CheckResult>> run({
    required List<Target> targets,
    required Mode mode,
    required bool connected,
  }) async {
    final sites = <String>[
      for (final t in targets)
        if (t.domains.isNotEmpty) t.domains.first,
    ].take(maxSites).toList();

    final results = <CheckResult>[
      if (connected) await _everyday(),
      for (final site in sites) ...await _site(site, mode),
    ];
    if (sites.isEmpty) {
      results.add(const CheckResult(CheckStatus.warn, 'No websites to test',
          'Only programs are picked. Start the game to see if it connects.'));
    }
    if (mode == Mode.full) results.addAll(await _tunnel(connected));
    return results;
  }

  /// SplitPass must never cost the rest of the PC its connection.
  Future<CheckResult> _everyday() async {
    try {
      final (status, _) = await _get(everydayUrl, timeout);
      if (status < 500) {
        return const CheckResult(CheckStatus.ok, 'Everyday sites work',
            "Everything you didn't pick keeps its normal connection.");
      }
    } catch (_) {
      // Reported below.
    }
    return const CheckResult(CheckStatus.fail, "Everyday sites don't open",
        'SplitPass may be getting in the way of your normal connection. '
            'Disconnect, and send the logs from Settings with a bug report.');
  }

  Future<List<CheckResult>> _site(String host, Mode mode) async {
    try {
      final addresses = await _lookup(host).timeout(timeout);
      if (addresses.isEmpty) throw const SocketException('no addresses');
    } catch (_) {
      return [
        CheckResult(CheckStatus.fail, "Can't find $host",
            'The name lookup failed. Your provider may block it; connect '
                'first, or try the other mode.'),
      ];
    }
    try {
      final (status, _) = await _get(Uri.https(host), timeout);
      return [
        if (status < 500)
          CheckResult(CheckStatus.ok, '$host opens', 'It answered ($status).')
        else
          CheckResult(CheckStatus.warn, '$host answered with an error',
              "The site's own server reported $status. That's on their side."),
      ];
    } on TimeoutException {
      return [
        CheckResult(CheckStatus.fail, "$host doesn't answer",
            mode == Mode.light
                ? 'No answer within ${timeout.inSeconds} s. It looks '
                    "blocked by address, which light mode can't get "
                    'around. Try full mode.'
                : 'No answer within ${timeout.inSeconds} s. It looks blocked.'),
      ];
    } catch (_) {
      return [
        CheckResult(CheckStatus.fail, "$host doesn't open",
            'The connection was cut. It looks blocked.'),
      ];
    }
  }

  Future<List<CheckResult>> _tunnel(bool connected) async {
    if (!connected) {
      return const [
        CheckResult(CheckStatus.warn, 'WARP not tested',
            'Connect first, then check again to test the tunnel.'),
      ];
    }
    final String body;
    try {
      final (status, text) = await _get(Uri.parse(traceUrl), timeout);
      if (status != 200) throw HttpException('$status');
      body = text;
    } catch (_) {
      return const [
        CheckResult(CheckStatus.fail, "WARP doesn't answer",
            'The tunnel is up but nothing comes back. Disconnect and connect '
                'again to try another endpoint.'),
      ];
    }
    if (!traceSaysWarp(body)) {
      return const [
        CheckResult(CheckStatus.fail, 'Not going through WARP',
            'Traffic leaves without the tunnel. Disconnect and connect '
                'again.'),
      ];
    }
    final loc = traceLocation(body);
    return [
      CheckResult(CheckStatus.ok, 'Going through WARP',
          loc == null ? 'The tunnel works.' : 'The tunnel works and exits in $loc.'),
      if (loc != null && loc == _home)
        CheckResult(CheckStatus.warn, 'WARP exits in your own country',
            'Apps still see your country. Roblox may refuse some games '
                '(error 524) or hide them from search, and voice may stay '
                'off. WARP places its exits near you, so reconnecting rarely '
                'changes this; a VPN with an exit abroad does.'),
    ];
  }
}
