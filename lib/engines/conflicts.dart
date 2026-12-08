import 'dart:io';

import 'tunnel/singbox_config.dart' show tunName;

/// Lists the names of network adapters on this PC. Swapped out in tests.
typedef AdapterLister = Future<List<String>> Function();

Future<List<String>> _listAdapters() async => [
      for (final i in await NetworkInterface.list(
        includeLoopback: false,
        includeLinkLocal: true,
      ))
        i.name,
    ];

/// Adapter names that belong to other VPN or tunnel apps. Two tunnels that
/// both take over routing fight each other, and the loser looks like a
/// SplitPass bug.
final _otherTunnel = RegExp(
  r'wireguard|wintun|openvpn|tap-windows|nordlynx|proton|cloudflare ?warp|'
  r'mullvad|expressvpn|surfshark|windscribe|tailscale|zerotier|hamachi|'
  r'\bvpn\b',
  caseSensitive: false,
);

/// Finds other VPN or tunnel adapters that are up right now. SplitPass's own
/// adapter (left over from a crash) doesn't count.
Future<List<String>> otherTunnels({AdapterLister? list}) async {
  final names = await (list ?? _listAdapters)();
  return [
    for (final name in names)
      if (name != tunName && _otherTunnel.hasMatch(name)) name,
  ];
}

/// The sentence shown when [adapters] are in the way of full mode.
String conflictMessage(List<String> adapters) =>
    'Another VPN is on (${adapters.join(', ')}). Two VPNs at once break each '
    "other: turn the other one off, then connect again. Light mode doesn't "
    'mind it.';
