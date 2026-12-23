import 'dart:convert';
import 'dart:io';

import 'package:crypto/crypto.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/update/updater.dart';

Map<String, Object?> release(
  String tag, {
  bool prerelease = false,
  bool draft = false,
  List<String> assets = const ['-android.apk', '-android.apk.sha256'],
}) => {
  'tag_name': tag,
  'prerelease': prerelease,
  'draft': draft,
  'html_url': 'https://github.com/x/y/releases/tag/$tag',
  'body': 'Notes for $tag',
  'assets': [
    for (final a in assets)
      {
        'name': 'xendale-$tag$a',
        'browser_download_url':
            'https://github.com/x/y/releases/download/$tag/xendale-$tag$a',
      },
  ],
};

class FakeHost implements UpdateHost {
  FakeHost(this.releases);
  List<Object?> releases;
  List<int> apk = utf8.encode('apk bytes');
  String? checksumOverride;
  String installReply = 'started';
  final installed = <String>[];
  final opened = <Uri>[];
  Object? fail;

  @override
  Future<String> getText(Uri url) async {
    if (fail != null) throw fail!;
    if (url.path.endsWith('.sha256')) {
      return checksumOverride ?? '${sha256.convert(apk)}  xendale.apk\n';
    }
    return jsonEncode(releases);
  }

  @override
  Future<void> download(Uri url, File to, void Function(int, int) p) async =>
      to.writeAsBytes(apk);

  @override
  Future<String> install(File apk) async {
    installed.add(apk.path);
    return installReply;
  }

  @override
  Future<void> openInBrowser(Uri url) async => opened.add(url);
}

void main() {
  late Directory tmp;
  setUp(() => tmp = Directory.systemTemp.createTempSync('upd'));
  tearDown(() => tmp.deleteSync(recursive: true));

  Updater make(
    FakeHost host, {
    String current = '1.0.0',
    TargetPlatform platform = TargetPlatform.android,
    List<UpdateView>? log,
  }) => Updater(
    host: host,
    platform: platform,
    cacheDir: tmp,
    current: current,
    publish: (v) => log?.add(v),
  );

  group('Version', () {
    test('orders releases and pre-releases', () {
      final v = [
        '1.0.0',
        '1.1.0-beta.1',
        '1.1.0-beta.2',
        '1.1.0-beta.10',
        '1.1.0',
        'v1.1.1',
        '2.0.0',
      ].map((s) => Version.tryParse(s)!).toList();
      for (var i = 1; i < v.length; i++) {
        expect(v[i] > v[i - 1], isTrue, reason: '${v[i]} > ${v[i - 1]}');
      }
    });
    test('rejects things that are not versions', () {
      expect(Version.tryParse('latest'), isNull);
      expect(Version.tryParse('1.2'), isNull);
      expect(Version.tryParse(''), isNull);
    });
  });

  test('stable skips pre-releases and drafts; beta takes them', () {
    final list = [
      release('v1.2.0'),
      release('v1.3.0-beta.1', prerelease: true),
      release('v9.0.0', draft: true),
    ];
    expect(
      pickRelease(list, 'stable', TargetPlatform.android)!.version.toString(),
      '1.2.0',
    );
    expect(
      pickRelease(list, 'beta', TargetPlatform.android)!.version.toString(),
      '1.3.0-beta.1',
    );
  });

  test('test builds and Linux say updates are unsupported', () async {
    final host = FakeHost([release('v2.0.0')]);
    final dev = make(host, current: '');
    expect(dev.view.state, 'unsupported');
    await dev.check();
    expect(dev.view.state, 'unsupported');
    expect(
      make(host, platform: TargetPlatform.linux).view.state,
      'unsupported',
    );
  });

  test('finds a newer release, or says up to date', () async {
    final host = FakeHost([release('v1.0.0'), release('v1.1.0')]);
    final u = make(host);
    await u.check();
    expect(u.view.state, 'available');
    expect(u.view.availableVersion, '1.1.0');
    expect(u.view.notes, 'Notes for v1.1.0');
    host.releases = [release('v1.0.0')];
    await u.check();
    expect(u.view.state, 'up_to_date');
    expect(u.view.availableVersion, isNull);
  });

  test('a failed check shows why', () async {
    final host = FakeHost([])..fail = const SocketException('no route');
    final u = make(host);
    await u.check();
    expect(u.view.state, 'failed');
    expect(u.view.reason, contains('no route'));
  });

  test('Android downloads, verifies and opens the installer', () async {
    final log = <UpdateView>[];
    final host = FakeHost([release('v1.1.0')]);
    final u = make(host, log: log);
    await u.check();
    await u.open();
    expect(log.map((v) => v.state), ['available', 'downloading', 'ready']);
    expect(host.installed.single, endsWith('update-1.1.0.apk'));
  });

  test(
    'a download that fails its checksum is deleted, never installed',
    () async {
      final host = FakeHost([release('v1.1.0')])
        ..checksumOverride = '${'0' * 64}  xendale.apk';
      final u = make(host);
      await u.check();
      await u.open();
      expect(u.view.state, 'failed');
      expect(host.installed, isEmpty);
      expect(
        File('${tmp.path}/updates/update-1.1.0.apk').existsSync(),
        isFalse,
      );
    },
  );

  test('a release without a checksum is refused', () async {
    final host = FakeHost([
      release('v1.1.0', assets: ['-android.apk']),
    ]);
    final u = make(host);
    await u.check();
    await u.open();
    expect(u.view.state, 'failed');
    expect(host.installed, isEmpty);
  });

  test('asks for the install permission when Android needs it', () async {
    final host = FakeHost([release('v1.1.0')])
      ..installReply = 'needs_permission';
    final u = make(host);
    await u.check();
    await u.open();
    expect(u.view.state, 'ready');
    expect(u.view.reason, contains('Install unknown apps'));
  });

  test('desktop opens the release page', () async {
    final host = FakeHost([
      release('v1.1.0', assets: ['-macos.zip']),
    ]);
    final u = make(host, platform: TargetPlatform.macOS);
    await u.check();
    await u.open();
    expect(host.opened.single.path, endsWith('/tag/v1.1.0'));
    expect(host.installed, isEmpty);
  });

  test('switching to beta checks again', () async {
    final host = FakeHost([
      release('v1.0.0'),
      release('v1.1.0-beta.1', prerelease: true),
    ]);
    final u = make(host);
    await u.check();
    expect(u.view.state, 'up_to_date');
    await u.setChannel('beta');
    expect(u.view.channel, 'beta');
    expect(u.view.availableVersion, '1.1.0-beta.1');
  });
}
