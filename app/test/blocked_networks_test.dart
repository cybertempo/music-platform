import 'dart:async';

import 'package:app_api/app_api.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/platform/blocked_networks.dart';
import 'package:music_app/platform/newpipe_resolver.dart';
import 'package:music_app/src/rust/api/blocked.dart';
import 'package:music_app/src/rust/api/host.dart';

class FakePort implements BlockedNetworksPort {
  final events$ = StreamController<BlockedNetworkDto>.broadcast(sync: true);
  bool on = false;
  bool broken = false;
  @override
  Stream<BlockedNetworkDto> events() => events$.stream;
  @override
  bool mobileData() => on;
  @override
  void setMobileData(bool value) {
    if (broken) throw StateError('no library');
    on = value;
  }
}

void main() {
  final messenger =
      TestWidgetsFlutterBinding.ensureInitialized().defaultBinaryMessenger;
  late FakePort port;
  late BlockedNetworks networks;
  final calls = <MethodCall>[];

  void phone(MethodChannel channel, Object? Function(MethodCall) answer) {
    messenger.setMockMethodCallHandler(channel, (call) async {
      calls.add(call);
      return answer(call);
    });
    addTearDown(() => messenger.setMockMethodCallHandler(channel, null));
  }

  BlockedNetwork shown() =>
      (networks.state.current as Supported<BlockedNetwork>).value;

  setUp(() {
    calls.clear();
    port = FakePort();
    networks = BlockedNetworks(port);
  });

  test('switched off, there is nothing to show or do', () async {
    expect(networks.state.current, isA<Unsupported>());
    expect(await networks.allowMobile(true), isNull);
    expect(await networks.openInYouTube('ytmusic:abc'), isNull);
    expect(port.on, isFalse);
  });

  test('mobile data is off until the listener turns it on', () async {
    networks.start();
    expect(shown().mobileData, isFalse);
    expect(await networks.allowMobile(true), isA<Ack>());
    expect(shown().mobileData, isTrue);
  });

  test('a choice that could not be kept is not shown as made', () async {
    networks.start();
    port.broken = true;
    expect(await networks.allowMobile(true), isA<Rejected>());
    expect(shown().mobileData, isFalse);
  });

  test('a refusal shows when the network is asked again', () {
    networks.start();
    port.events$.add(
      const BlockedNetworkDto(askAgainAt: 5000, overMobile: true),
    );
    expect(shown(), (askAgainAt: 5000, mobileData: false, overMobile: true));
    port.events$.add(const BlockedNetworkDto(overMobile: false));
    expect(shown().askAgainAt, isNull);
  });

  test('only YouTube songs open in YouTube', () async {
    networks.start();
    phone(BlockedNetworks.channel, (_) => true);
    expect(await networks.openInYouTube('ytmusic:a-b_c'), isA<Ack>());
    expect(calls.single.arguments, {'id': 'a-b_c'});
    expect(await networks.openInYouTube('local:7'), isA<Rejected>());
    expect(calls, hasLength(1));
  });

  test('a phone with nothing to open it in says so', () async {
    networks.start();
    phone(BlockedNetworks.channel, (_) => false);
    expect(await networks.openInYouTube('ytmusic:abc'), isA<Rejected>());
  });

  group('over mobile data', () {
    const request = HostFetchRequestDto(
      url: 'https://a.example/x',
      headers: [('User-Agent', 'ua')],
      start: 0,
      end: 3,
    );

    test('the lookup says which network it wants', () async {
      phone(NewPipeResolver.channel, (_) => null);
      await NewPipeResolver.resolve(
        const HostResolveRequestDto(
          source: 'ytmusic',
          localId: 'abc',
          preferredCodecs: [],
          overMobile: true,
        ),
      );
      expect((calls.single.arguments as Map)['overMobile'], isTrue);
    });

    test('bytes and failures come back typed', () async {
      Object? answer = {
        'ok': true,
        'bytes': Uint8List.fromList([1, 2, 3]),
      };
      phone(NewPipeResolver.channel, (_) => answer);
      final ok = await fetchOverMobile(request) as HostFetchReplyDto_Ok;
      expect(ok.field0, [1, 2, 3]);
      answer = {'ok': false, 'failure': 'offline'};
      final no = await fetchOverMobile(request) as HostFetchReplyDto_Failed;
      expect(no.failure, HostFailureDto.offline);
      answer = {'ok': true};
      expect(await fetchOverMobile(request), isA<HostFetchReplyDto_Failed>());
    });
  });
}
