import 'dart:convert';
import 'dart:io';

/// A registered Cloudflare WARP device: everything sing-box needs to open a
/// WireGuard tunnel to WARP, plus the account id and token for later API
/// calls.
///
/// [privateKey] and [token] are secrets. They are never logged, and
/// [toString] leaves them out.
class WarpIdentity {
  WarpIdentity({
    required this.id,
    required this.token,
    required this.privateKey,
    required this.peerPublicKey,
    required this.addressV4,
    required this.addressV6,
    required List<int> reserved,
    this.peerHost,
  }) : reserved = List.unmodifiable(reserved) {
    _checkKey(privateKey, 'private key');
    _checkKey(peerPublicKey, 'peer public key');
    if (this.reserved.length != 3 || this.reserved.any((b) => b < 0 || b > 255)) {
      throw const FormatException('WARP reserved bytes must be 3 bytes');
    }
    _checkAddress(addressV4, InternetAddressType.IPv4);
    _checkAddress(addressV6, InternetAddressType.IPv6);
    if (id.isEmpty || token.isEmpty) {
      throw const FormatException('WARP id and token must not be empty');
    }
  }

  /// The device id Cloudflare assigned.
  final String id;

  /// Bearer token for this device. Secret.
  final String token;

  /// Our WireGuard private key, base64. Secret.
  final String privateKey;

  /// Cloudflare's WireGuard public key, base64.
  final String peerPublicKey;

  /// Our tunnel addresses, without prefix length.
  final String addressV4;
  final String addressV6;

  /// The 3 "reserved" bytes WARP expects in every WireGuard packet header,
  /// decoded from the account's `client_id`.
  final List<int> reserved;

  /// The endpoint Cloudflare suggested, such as
  /// `engage.cloudflareclient.com:2408`. Informational only; the app tries its
  /// own list of endpoints.
  final String? peerHost;

  Map<String, dynamic> toJson() => {
        'version': 1,
        'id': id,
        'token': token,
        'privateKey': privateKey,
        'peerPublicKey': peerPublicKey,
        'addressV4': addressV4,
        'addressV6': addressV6,
        'reserved': reserved,
        if (peerHost != null) 'peerHost': peerHost,
      };

  factory WarpIdentity.fromJson(Map<String, dynamic> json) {
    final reserved = json['reserved'];
    return WarpIdentity(
      id: _string(json, 'id'),
      token: _string(json, 'token'),
      privateKey: _string(json, 'privateKey'),
      peerPublicKey: _string(json, 'peerPublicKey'),
      addressV4: _string(json, 'addressV4'),
      addressV6: _string(json, 'addressV6'),
      reserved: reserved is List ? reserved.whereType<int>().toList() : const [],
      peerHost: json['peerHost'] as String?,
    );
  }

  @override
  String toString() => 'WarpIdentity($id, $addressV4, $addressV6)';
}

String _string(Map<String, dynamic> json, String key) {
  final value = json[key];
  if (value is String && value.isNotEmpty) return value;
  throw FormatException('WARP identity is missing "$key"');
}

/// The addresses end up in the sing-box config, so only plain IPs pass.
void _checkAddress(String value, InternetAddressType type) {
  final address = InternetAddress.tryParse(value);
  if (address == null || address.type != type) {
    throw FormatException('WARP address "$value" is not a valid ${type.name}');
  }
}

void _checkKey(String key, String what) {
  try {
    if (base64Decode(key).length == 32) return;
  } on FormatException {
    // Falls through to the error below.
  }
  throw FormatException('WARP $what is not a 32-byte base64 key');
}
