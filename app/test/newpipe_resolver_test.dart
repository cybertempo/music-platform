import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/platform/newpipe_resolver.dart';
import 'package:music_app/src/rust/api/host.dart';

void main() {
  test('stream reply maps to typed DTO', () {
    final r = replyFromMap({
      'ok': true,
      'url': 'https://example.invalid/a',
      'headers': {'User-Agent': 'ua'},
      'codec': 'opus',
      'container': 'webm',
      'bitrateKbps': 160,
      'contentLength': 4000000,
      'expiresAtUnixMs': 1700000000000,
      'chunkBytes': 1048576,
      'resolvedBy': 'newpipe/0.27.1',
    });
    final s = (r as HostResolveReplyDto_Ok).field0;
    expect(s.codec, HostCodecDto.opus);
    expect(s.container, HostContainerDto.webm);
    expect(s.headers, [('User-Agent', 'ua')]);
    expect(s.contentLength, BigInt.from(4000000));
    expect(s.chunkBytes, BigInt.from(1048576));
  });

  test('failure kinds map, unknown ones become other', () {
    final blocked = replyFromMap({
      'ok': false,
      'failure': 'blocked_by_provider',
      'message': 'bot check',
    });
    expect(
      (blocked as HostResolveReplyDto_Failed).failure,
      HostFailureDto.blockedByProvider,
    );
    final odd = replyFromMap({'ok': false, 'failure': 'new_kind'});
    expect((odd as HostResolveReplyDto_Failed).failure, HostFailureDto.other);
  });

  test(
    'works as soon as the Android side is there, also if it came late',
    () async {
      final messenger =
          TestWidgetsFlutterBinding.ensureInitialized().defaultBinaryMessenger;
      const req = HostResolveRequestDto(
        source: 'ytmusic',
        localId: 'abcdefghijk',
        preferredCodecs: [HostCodecDto.opus],
        overMobile: false,
      );
      expect(await NewPipeResolver.version(), 'newpipe');
      final early = await NewPipeResolver.resolve(req);
      expect(
        (early as HostResolveReplyDto_Failed).failure,
        HostFailureDto.other,
      );

      messenger.setMockMethodCallHandler(
        NewPipeResolver.channel,
        (call) async => call.method == 'version'
            ? 'newpipe/1'
            : {'ok': true, 'url': 'https://example.invalid/a', 'codec': 'opus'},
      );
      addTearDown(
        () => messenger.setMockMethodCallHandler(NewPipeResolver.channel, null),
      );
      expect(await NewPipeResolver.version(), 'newpipe/1');
      expect(await NewPipeResolver.resolve(req), isA<HostResolveReplyDto_Ok>());
    },
  );

  test('malformed replies fail instead of throwing', () {
    expect(replyFromMap(null), isA<HostResolveReplyDto_Failed>());
    expect(
      replyFromMap({'ok': true, 'codec': 'opus'}),
      isA<HostResolveReplyDto_Failed>(),
    );
    expect(
      replyFromMap({'ok': true, 'url': 'https://x.invalid', 'codec': 'flac?'}),
      isA<HostResolveReplyDto_Failed>(),
    );
  });
}
