import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:cryptography/cryptography.dart';
import 'package:http/http.dart' as http;

import 'warp_identity.dart';

/// The WARP client API version. The same registration call `wgcf` makes.
const warpApiVersion = 'v0a2158';
const warpApiBase = 'https://api.cloudflareclient.com/$warpApiVersion';

/// Generic client identifiers, the same ones every open-source WARP client
/// sends. Nothing about the user or the PC goes in the request.
const warpHeaders = {
  'User-Agent': 'okhttp/3.12.1',
  'CF-Client-Version': 'a-6.11-2158',
  'Content-Type': 'application/json; charset=UTF-8',
};

/// The WARP API couldn't be reached: blocked, offline or timed out. Worth
/// retrying through GoodbyeDPI.
class WarpUnreachable implements Exception {
  WarpUnreachable(this.cause);
  final Object cause;

  @override
  String toString() => "Couldn't reach Cloudflare's WARP service ($cause).";
}

/// The WARP API answered, but not with a usable registration.
class WarpRejected implements Exception {
  WarpRejected(this.message);
  final String message;

  @override
  String toString() => 'Cloudflare refused the WARP registration: $message';
}

/// Registers a new WARP device.
class WarpClient {
  WarpClient({
    http.Client? httpClient,
    this.timeout = const Duration(seconds: 15),
    DateTime Function()? clock,
  })  : _http = httpClient ?? http.Client(),
        _clock = clock ?? DateTime.now;

  final http.Client _http;
  final Duration timeout;
  final DateTime Function() _clock;

  /// Creates a WireGuard key pair, registers its public key with Cloudflare
  /// and returns the identity. The private key never leaves this PC.
  Future<WarpIdentity> register() async {
    final keyPair = await X25519().newKeyPair();
    final privateKey = base64Encode(await keyPair.extractPrivateKeyBytes());
    final publicKey = base64Encode((await keyPair.extractPublicKey()).bytes);

    final body = jsonEncode({
      'key': publicKey,
      'install_id': '',
      'fcm_token': '',
      'tos': _clock().toUtc().toIso8601String(),
      'type': 'Android',
      'locale': 'en_US',
    });
    final reg = await _send(() =>
        _http.post(Uri.parse('$warpApiBase/reg'), headers: warpHeaders, body: body));
    var identity = parseRegistration(reg, privateKey: privateKey);

    // New devices can come back with WARP switched off; switch it on.
    if (reg['warp_enabled'] == false) {
      final enabled = await _send(() => _http.patch(
            Uri.parse('$warpApiBase/reg/${Uri.encodeComponent(identity.id)}'),
            headers: {...warpHeaders, 'Authorization': 'Bearer ${identity.token}'},
            body: jsonEncode({'warp_enabled': true}),
          ));
      if (enabled.containsKey('config')) {
        identity = parseRegistration(
            {...enabled, 'id': identity.id, 'token': identity.token},
            privateKey: privateKey);
      }
    }
    return identity;
  }

  void close() => _http.close();

  Future<Map<String, dynamic>> _send(Future<http.Response> Function() request) async {
    final http.Response response;
    try {
      response = await request().timeout(timeout);
    } on TimeoutException catch (e) {
      throw WarpUnreachable(e);
    } on SocketException catch (e) {
      throw WarpUnreachable(e);
    } on TlsException catch (e) {
      // Includes certificate errors, which is what a provider intercepting
      // TLS looks like. The retry through GoodbyeDPI still checks
      // certificates.
      throw WarpUnreachable(e);
    } on http.ClientException catch (e) {
      throw WarpUnreachable(e);
    }
    if (response.statusCode < 200 || response.statusCode >= 300) {
      throw WarpRejected('HTTP ${response.statusCode}');
    }
    try {
      final json = jsonDecode(response.body);
      if (json is Map<String, dynamic>) return json;
    } on FormatException {
      // Falls through to the error below.
    }
    throw WarpRejected('the answer was not valid JSON');
  }
}

/// Builds an identity from a registration answer. Throws [WarpRejected] when
/// a field is missing or malformed, so a half-valid answer is never saved.
WarpIdentity parseRegistration(Map<String, dynamic> reg,
    {required String privateKey}) {
  try {
    final config = reg['config'] as Map<String, dynamic>;
    final peer = (config['peers'] as List).first as Map<String, dynamic>;
    final addresses = (config['interface'] as Map<String, dynamic>)['addresses']
        as Map<String, dynamic>;
    final endpoint = peer['endpoint'];
    return WarpIdentity(
      id: reg['id'] as String,
      token: reg['token'] as String,
      privateKey: privateKey,
      peerPublicKey: peer['public_key'] as String,
      addressV4: addresses['v4'] as String,
      addressV6: addresses['v6'] as String,
      reserved: base64Decode(config['client_id'] as String),
      peerHost: endpoint is Map ? endpoint['host'] as String? : null,
    );
  } on TypeError {
    throw WarpRejected('the answer is missing a field');
  } on StateError {
    throw WarpRejected('the answer has no WireGuard peer');
  } on FormatException catch (e) {
    throw WarpRejected(e.message);
  }
}
