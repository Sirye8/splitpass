import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:cryptography/cryptography.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:splitpass/warp/secret_codec.dart';
import 'package:splitpass/warp/warp_client.dart';
import 'package:splitpass/warp/warp_identity.dart';
import 'package:splitpass/warp/warp_store.dart';

/// Reversible stand-in for DPAPI, so the store can be tested on Linux.
class XorCodec implements SecretCodec {
  @override
  Uint8List protect(List<int> plain) =>
      Uint8List.fromList([for (final b in plain) b ^ 0x5a]);

  @override
  Uint8List unprotect(List<int> sealed) => protect(sealed);
}

final _fixture = File('test/fixtures/warp_reg.json').readAsStringSync();

WarpIdentity _identity() => WarpIdentity(
      id: 'dev-1',
      token: 'secret-token',
      privateKey: base64Encode(List.filled(32, 7)),
      peerPublicKey: base64Encode(List.filled(32, 9)),
      addressV4: '172.16.0.2',
      addressV6: '2606:4700:110:8a36::2',
      reserved: [1, 2, 3],
    );

void main() {
  group('WarpClient', () {
    test('registers a new key and parses the answer', () async {
      late http.Request sent;
      final client = WarpClient(
        clock: () => DateTime.utc(2026, 12, 7, 16),
        httpClient: MockClient((request) async {
          sent = request;
          return http.Response(_fixture, 200);
        }),
      );

      final identity = await client.register();

      expect(sent.method, 'POST');
      expect(sent.url.toString(),
          'https://api.cloudflareclient.com/v0a2158/reg');
      expect(sent.headers['User-Agent'], 'okhttp/3.12.1');
      expect(sent.headers['CF-Client-Version'], isNotEmpty);
      final body = jsonDecode(sent.body) as Map<String, dynamic>;
      expect(body['type'], 'Android');
      expect(body['tos'], '2026-12-07T16:00:00.000Z');
      expect(body['install_id'], '');

      // The public key sent belongs to the private key kept.
      final kept = await X25519()
          .newKeyPairFromSeed(base64Decode(identity.privateKey));
      expect(base64Encode((await kept.extractPublicKey()).bytes), body['key']);
      expect(body.keys, isNot(contains('privateKey')));

      expect(identity.id, '00000000-0000-0000-0000-000000000001');
      expect(identity.token, 'test-token-not-real');
      expect(identity.peerPublicKey,
          'bmXOC+F1FxEMF9dyiK2H5/1SUtzH0JuVo51h2wPfgyo=');
      expect(identity.addressV4, '172.16.0.2');
      expect(identity.addressV6, '2606:4700:110:8a36::2');
      expect(identity.reserved, [1, 2, 3]);
      expect(identity.peerHost, 'engage.cloudflareclient.com:2408');
    });

    test('switches WARP on when the new device has it off', () async {
      final requests = <http.Request>[];
      final client = WarpClient(
        httpClient: MockClient((request) async {
          requests.add(request);
          if (request.method == 'POST') {
            final reg = jsonDecode(_fixture) as Map<String, dynamic>;
            reg['warp_enabled'] = false;
            return http.Response(jsonEncode(reg), 200);
          }
          return http.Response(_fixture, 200);
        }),
      );
      await client.register();
      expect(requests, hasLength(2));
      final patch = requests.last;
      expect(patch.method, 'PATCH');
      expect(patch.url.path,
          '/v0a2158/reg/00000000-0000-0000-0000-000000000001');
      expect(patch.headers['Authorization'], 'Bearer test-token-not-real');
      expect(jsonDecode(patch.body), {'warp_enabled': true});
    });

    test('an error status is a rejection', () async {
      final client = WarpClient(
          httpClient: MockClient((_) async => http.Response('nope', 429)));
      expect(client.register(), throwsA(isA<WarpRejected>()));
    });

    test('a broken answer is a rejection, not a crash', () async {
      final reg = jsonDecode(_fixture) as Map<String, dynamic>;
      (reg['config'] as Map<String, dynamic>)['peers'] = [];
      final client = WarpClient(
          httpClient:
              MockClient((_) async => http.Response(jsonEncode(reg), 200)));
      expect(client.register(), throwsA(isA<WarpRejected>()));

      final garbage = WarpClient(
          httpClient: MockClient((_) async => http.Response('<html>', 200)));
      expect(garbage.register(), throwsA(isA<WarpRejected>()));
    });

    test('a network failure means unreachable', () async {
      final client = WarpClient(
          httpClient: MockClient(
              (_) async => throw const SocketException('connection reset')));
      expect(client.register(), throwsA(isA<WarpUnreachable>()));
    });

    test('a certificate error means unreachable too', () async {
      final client = WarpClient(
          httpClient: MockClient(
              (_) async => throw const HandshakeException('bad certificate')));
      expect(client.register(), throwsA(isA<WarpUnreachable>()));
    });

    test('tunnel addresses that are not IPs are rejected', () async {
      final reg = jsonDecode(_fixture) as Map<String, dynamic>;
      final iface = (reg['config'] as Map<String, dynamic>)['interface']
          as Map<String, dynamic>;
      (iface['addresses'] as Map<String, dynamic>)['v4'] = '172.16.0.2"}';
      final client = WarpClient(
          httpClient:
              MockClient((_) async => http.Response(jsonEncode(reg), 200)));
      expect(client.register(), throwsA(isA<WarpRejected>()));
    });
  });

  test('WarpIdentity rejects malformed keys and reserved bytes', () {
    final good = _identity().toJson();
    expect(() => WarpIdentity.fromJson({...good, 'privateKey': 'short'}),
        throwsFormatException);
    expect(() => WarpIdentity.fromJson({...good, 'reserved': [1, 2]}),
        throwsFormatException);
    expect(() => WarpIdentity.fromJson({...good, 'token': ''}),
        throwsFormatException);
    expect(() => WarpIdentity.fromJson({...good, 'addressV6': '172.16.0.2'}),
        throwsFormatException);
    expect(_identity().toString(), isNot(contains('secret-token')));
  });

  group('WarpStore', () {
    late Directory dir;
    late WarpStore store;

    setUp(() {
      dir = Directory.systemTemp.createTempSync('splitpass_warp_');
      store = WarpStore(file: File('${dir.path}/warp.json'), codec: XorCodec());
    });
    tearDown(() => dir.deleteSync(recursive: true));

    test('saves encrypted and loads back', () async {
      await store.save(_identity());
      final raw = store.file.readAsStringSync();
      expect(raw, isNot(contains('secret-token')));
      expect((await store.load())!.toJson(), _identity().toJson());
    });

    test('obtain reuses the saved identity without the network', () async {
      await store.save(_identity());
      final offline = WarpClient(
          httpClient: MockClient((_) async => fail('no network call expected')));
      expect((await store.obtain(offline)).id, 'dev-1');
    });

    test('obtain registers and saves when there is nothing saved', () async {
      final client = WarpClient(
          httpClient: MockClient((_) async => http.Response(_fixture, 200)));
      final identity = await store.obtain(client);
      expect((await store.load())!.id, identity.id);
    });

    test('obtain retries through GoodbyeDPI when the API is blocked', () async {
      var blocked = true;
      var usedDpi = false;
      final client = WarpClient(
          httpClient: MockClient((_) async {
        if (blocked) throw const SocketException('reset by peer');
        return http.Response(_fixture, 200);
      }));
      Future<T> throughDpi<T>(Future<T> Function() action) {
        usedDpi = true;
        blocked = false;
        return action();
      }

      final identity = await store.obtain(client, throughDpi: throughDpi);
      expect(usedDpi, isTrue);
      expect(identity.token, 'test-token-not-real');
    });

    test('obtain without a fallback reports the block', () async {
      final client = WarpClient(
          httpClient: MockClient(
              (_) async => throw const SocketException('reset by peer')));
      expect(store.obtain(client), throwsA(isA<WarpUnreachable>()));
    });

    test('an unreadable file is set aside', () async {
      store.file.writeAsStringSync('not base64 at all!');
      expect(await store.load(), isNull);
      expect(File('${store.file.path}.bad').existsSync(), isTrue);
      expect(store.file.existsSync(), isFalse);
    });
  });

  test('DPAPI round trip', () {
    const codec = DpapiCodec();
    final sealed = codec.protect(utf8.encode('hello'));
    expect(utf8.decode(sealed, allowMalformed: true), isNot(contains('hello')));
    expect(utf8.decode(codec.unprotect(sealed)), 'hello');
  }, skip: !Platform.isWindows);

  test('WarpStore registers once when two connects overlap', () async {
    final dir = await Directory.systemTemp.createTemp('splitpass_warp_once');
    addTearDown(() => dir.delete(recursive: true));
    var registrations = 0;
    final store = WarpStore(file: File('${dir.path}/warp.json'), codec: XorCodec());
    final client = WarpClient(
      httpClient: MockClient((request) async {
        registrations++;
        await Future<void>.delayed(const Duration(milliseconds: 30));
        return http.Response(_fixture, 200);
      }),
    );
    final both = await Future.wait([store.obtain(client), store.obtain(client)]);
    expect(registrations, 1);
    expect(both[0].id, both[1].id);
    // Once saved, later calls read the file instead of registering.
    await store.obtain(client);
    expect(registrations, 1);
  });
}
