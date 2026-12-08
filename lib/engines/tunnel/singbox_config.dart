import 'dart:convert';

import '../../core/profile.dart';
import '../../core/targets.dart';
import '../../warp/warp_identity.dart';
import '../dpi/goodbyedpi_engine.dart' show dnsV4;

/// The name of the TUN adapter sing-box creates. Fixed, so a leftover
/// adapter can be found after a stop.
const tunName = 'SplitPass';

/// The TUN adapter's own addresses: small private ranges that don't clash
/// with home networks.
const tunAddresses = ['172.19.0.1/30', 'fdfe:dcba:9876::1/126'];

/// Where the health check asks whether traffic goes through WARP. The app's
/// own requests to `cloudflare.com` take the tunnel (see the last route rule).
const traceUrl = 'https://www.cloudflare.com/cdn-cgi/trace';

/// The app's own executable name, lowercase, as sing-box sees it.
const selfProcess = 'splitpass.exe';

/// A sing-box `process_path_regex` that matches any of [names] as the
/// program's file name, ignoring case. `process_name` would compare the
/// exact bytes, and Windows reports `RobloxPlayerBeta.exe` while the
/// profile holds `robloxplayerbeta.exe`.
String processPathRegex(Iterable<String> names) {
  final escaped =
      names.map((n) => n.replaceAllMapped(RegExp(r'[.^$+(){}\[\]]'),
          (m) => '\\${m[0]}'));
  return '(?i)(?:^|[\\\\/])(?:${escaped.join('|')})\$';
}

/// Builds the sing-box 1.12 config for full mode: a TUN adapter catches all
/// traffic, the profile's programs and domains go through the WARP
/// WireGuard tunnel, and everything else goes out directly.
///
/// The output is deterministic for the same inputs, so it can be compared
/// against a golden file.
Map<String, Object?> singBoxConfig({
  required Profile profile,
  required WarpIdentity identity,
  required WarpEndpoint endpoint,
}) {
  // A sing-box rule with an empty list matches everything, which would send
  // the whole PC through WARP. Empty lists are left out instead.
  final processes = profile.processes;
  final domains = profile.domains;

  return {
    'log': {'level': 'info', 'timestamp': false},
    'dns': {
      'servers': [
        {'type': 'https', 'tag': 'cf', 'server': '1.1.1.1', 'detour': 'warp'},
        // Not the `local` type: on Windows it asked the network's own DNS
        // server from behind the tunnel, and every lookup on the PC timed
        // out.
        {'type': 'udp', 'tag': 'plain', 'server': dnsV4},
      ],
      // The tunnel offers an IPv6 route, but many home networks have no
      // IPv6. Apps handed an IPv6 address then couldn't connect at all.
      'strategy': 'ipv4_only',
      'rules': [
        if (domains.isNotEmpty)
          {'domain_suffix': domains, 'action': 'route', 'server': 'cf'},
      ],
      'final': 'plain',
    },
    'inbounds': [
      {
        'type': 'tun',
        'tag': 'tun-in',
        'interface_name': tunName,
        'address': tunAddresses,
        'auto_route': true,
        'strict_route': true,
        'stack': 'system',
      },
    ],
    'endpoints': [
      {
        'type': 'wireguard',
        'tag': 'warp',
        'mtu': 1280,
        'address': [
          '${identity.addressV4}/32',
          '${identity.addressV6}/128',
        ],
        'private_key': identity.privateKey,
        'peers': [
          {
            'address': endpoint.host,
            'port': endpoint.port,
            'public_key': identity.peerPublicKey,
            'allowed_ips': ['0.0.0.0/0', '::/0'],
            'reserved': identity.reserved,
          },
        ],
      },
    ],
    'outbounds': [
      {'type': 'direct', 'tag': 'direct'},
    ],
    'route': {
      // Without this the WireGuard packets would loop back into the TUN.
      'auto_detect_interface': true,
      // Resolves the WARP endpoint's host name.
      'default_domain_resolver': 'plain',
      'rules': [
        {'action': 'sniff'},
        {'protocol': 'dns', 'action': 'hijack-dns'},
        if (processes.isNotEmpty)
          {
            'process_path_regex': [processPathRegex(processes)],
            'action': 'route',
            'outbound': 'warp',
          },
        if (domains.isNotEmpty)
          {'domain_suffix': domains, 'action': 'route', 'outbound': 'warp'},
        // The app's own health check and diagnostics. Both conditions must
        // match, so nothing else from the app is tunneled.
        {
          'process_path_regex': [processPathRegex([selfProcess])],
          'domain_suffix': ['cloudflare.com'],
          'action': 'route',
          'outbound': 'warp',
        },
      ],
      'final': 'direct',
    },
  };
}

/// [singBoxConfig] as indented JSON, the way it is written to disk.
String singBoxConfigJson({
  required Profile profile,
  required WarpIdentity identity,
  required WarpEndpoint endpoint,
}) =>
    '${const JsonEncoder.withIndent('  ').convert(singBoxConfig(
      profile: profile,
      identity: identity,
      endpoint: endpoint,
    ))}\n';

/// Reads the `warp=` line of a Cloudflare trace response: true for `on` or
/// `plus`, false for anything else.
bool traceSaysWarp(String body) {
  final match = RegExp(r'^warp=(\w+)\s*$', multiLine: true).firstMatch(body);
  final value = match?.group(1);
  return value == 'on' || value == 'plus';
}

/// Reads the `loc=` line of a Cloudflare trace response, such as `DE`.
String? traceLocation(String body) =>
    RegExp(r'^loc=([A-Z]{2})\s*$', multiLine: true).firstMatch(body)?.group(1);
