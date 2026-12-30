import 'dart:async';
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
  Completer<void>? downloadGate;
  int downloads = 0;
  Completer<void>? beforeWrite;
  final reached = Completer<void>();
  int checksumCalls = 0;
  final opened = <Uri>[];
  Object? fail;

  @override
  Future<String> getText(Uri url) async {
    if (fail != null) throw fail!;
    if (url.path.endsWith('.sha256')) {
      checksumCalls++;
      return checksumOverride ?? '${sha256.convert(apk)}  xendale.apk\n';
    }
    return jsonEncode(releases);
  }

  @override
  Future<void> download(Uri url, File to, void Function(int, int) p) async {
    if (fail != null) throw fail!;
    downloads++;
    final data = apk;
    if (!reached.isCompleted) reached.complete();
    await beforeWrite?.future;
    await to.writeAsBytes(data);
    await downloadGate?.future;
    p(apk.length, apk.length);
  }

  @override
  Future<String> install(File apk) async {
    installed.add(apk.path);
    return installReply;
  }

  @override
  Future<void> openInBrowser(Uri url) async => opened.add(url);
}

class FakeClient implements HttpClient {
  FakeClient(this.body, this.status);
  final Stream<List<int>> body;
  final int status;
  @override
  Future<HttpClientRequest> getUrl(Uri url) async => FakeRequest(this);
  @override
  dynamic noSuchMethod(Invocation i) => super.noSuchMethod(i);
}

class FakeRequest implements HttpClientRequest {
  FakeRequest(this.client);
  final FakeClient client;
  @override
  final headers = FakeHeaders();
  @override
  Future<HttpClientResponse> close() async => FakeResponse(client);
  @override
  dynamic noSuchMethod(Invocation i) => super.noSuchMethod(i);
}

class FakeHeaders implements HttpHeaders {
  @override
  void set(String name, Object value, {bool preserveHeaderCase = false}) {}
  @override
  dynamic noSuchMethod(Invocation i) => super.noSuchMethod(i);
}

class FakeResponse extends StreamView<List<int>> implements HttpClientResponse {
  FakeResponse(FakeClient c) : statusCode = c.status, super(c.body);
  @override
  final int statusCode;
  @override
  int get contentLength => -1;
  @override
  dynamic noSuchMethod(Invocation i) => super.noSuchMethod(i);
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

  test('the package this version came from is deleted at start', () {
    File file(String name, {int daysOld = 0}) =>
        File('${tmp.path}/updates/$name')
          ..createSync(recursive: true)
          ..setLastModifiedSync(
            DateTime.now().subtract(Duration(days: daysOld)),
          );
    final installed = file('update-1.0.0-1.apk');
    final waiting = file('update-1.1.0-1.apk');
    final forgotten = file('update-1.1.0-2.apk', daysOld: 3);
    make(FakeHost(const [])).clearInstalled();
    expect(installed.existsSync(), isFalse);
    expect(waiting.existsSync(), isTrue);
    expect(forgotten.existsSync(), isFalse);
  });

  test('Android downloads, verifies and opens the installer', () async {
    final log = <UpdateView>[];
    final host = FakeHost([release('v1.1.0')]);
    final u = make(host, log: log);
    await u.check();
    await u.open();
    expect(log.map((v) => v.state), ['available', 'downloading', 'ready']);
    expect(host.installed.single, contains('update-1.1.0-'));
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
      expect(Directory('${tmp.path}/updates').existsSync(), isFalse);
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

  test('an update given up before it starts asks for nothing', () async {
    final host = FakeHost([release('v2.0.0-beta.1')]);
    final u = make(host);
    await u.setChannel('beta');
    final old = u.open();
    await u.setChannel('stable');
    await old;
    expect(host.checksumCalls, 0);
  });

  test('an old download leaves a newer one alone', () async {
    final host = FakeHost([release('v2.0.0')])
      ..installReply = 'needs_permission';
    final u = make(host);
    await u.setChannel('stable');
    final gate = host.beforeWrite = Completer<void>();
    final old = u.open();
    await host.reached.future;
    await u.setChannel('beta');
    host.beforeWrite = null;
    host.apk = utf8.encode('second response');
    await u.open();
    final file = File(host.installed.single);
    expect(await file.readAsBytes(), host.apk);
    gate.complete();
    await old;
    expect(await file.readAsBytes(), host.apk);
  });

  test('another channel ends what the last one was doing', () async {
    final host = FakeHost([release('v1.0.0'), release('v2.0.0-beta.1')]);
    final log = <UpdateView>[];
    final u = make(host, log: log);
    // While it downloads.
    await u.setChannel('beta');
    host.downloadGate = Completer();
    final opening = u.open();
    await Future<void>.delayed(const Duration(milliseconds: 20));
    expect(u.view.state, 'downloading');
    await u.setChannel('stable');
    expect(u.view.state, 'up_to_date');
    log.clear();
    host.downloadGate!.complete();
    await opening;
    expect(host.installed, isEmpty);
    expect(log, isEmpty, reason: 'the old download says nothing any more');

    // And at once, before the download has started.
    await u.setChannel('beta');
    final again = u.open();
    await u.setChannel('stable');
    await again;
    expect(host.installed, isEmpty);
    expect(u.view.state, 'up_to_date');
    // The updater isn't stuck.
    host.releases = [release('v3.0.0')];
    await u.check();
    await u.open();
    expect(host.installed.single, contains('update-3.0.0-'));
  });

  test('a checked download is installed again without a network', () async {
    final host = FakeHost([release('v2.0.0')])
      ..installReply = 'needs_permission';
    final u = make(host);
    await u.check();
    await u.open();
    host
      ..installReply = 'started'
      ..fail = const SocketException('offline');
    await u.open();
    expect(host.installed, hasLength(2));
    expect((host.downloads, u.view.state), (1, 'ready'));

    // Not if the file changed since, or is gone.
    File(host.installed.last).writeAsStringSync('something else');
    await u.open();
    expect(host.installed, hasLength(2));
    expect(u.view.state, 'failed');
    host.fail = null;
    await u.open();
    expect((host.installed.length, host.downloads), (3, 2));
    File(host.installed.last).deleteSync();
    await u.open();
    expect((host.installed.length, host.downloads), (4, 3));

    // A newer version is downloaded.
    host.releases = [release('v2.1.0')];
    await u.check();
    await u.open();
    expect(host.installed.last, contains('update-2.1.0-'));
  });

  test('a file that is not this app is deleted, and says why', () async {
    for (final MapEntry(key: reply, value: why) in installRefusals.entries) {
      final host = FakeHost([release('v2.0.0')])..installReply = reply;
      final u = make(host);
      await u.check();
      await u.open();
      expect(u.view.state, 'failed');
      expect(u.view.reason, startsWith(why));
      expect(Directory('${tmp.path}/updates').existsSync(), isFalse);
    }
  });

  test('a download that breaks off leaves nothing behind', () async {
    final host = FakeHost([release('v2.0.0')]);
    final u = make(host);
    await u.check();
    host.downloadGate = Completer()..future.ignore();
    final opening = u.open();
    await Future<void>.delayed(const Duration(milliseconds: 20));
    host.downloadGate!.completeError(const SocketException('gone'));
    await opening;
    expect(u.view.state, 'failed');
    expect(Directory('${tmp.path}/updates').existsSync(), isFalse);
  });

  group('the real host', () {
    final url = Uri.parse('https://example.invalid/x');
    IoUpdateHost host(Stream<List<int>> body, {int status = 200}) =>
        IoUpdateHost(
          client: FakeClient(body, status),
          idle: const Duration(milliseconds: 50),
          textTime: const Duration(milliseconds: 200),
          downloadTime: const Duration(milliseconds: 200),
          maxText: 1000,
          maxDownload: 1000,
        );
    Stream<List<int>> stalls() =>
        (StreamController<List<int>>()..add(utf8.encode('half'))).stream;

    Stream<List<int>> drips() async* {
      while (true) {
        await Future<void>.delayed(const Duration(milliseconds: 10));
        yield [65];
      }
    }

    Stream<List<int>> floods() async* {
      while (true) {
        yield List.filled(100, 65);
      }
    }

    test('gives up on servers that stall, drip or never stop', () async {
      final file = File('${tmp.path}/f');
      for (final (body, error) in [
        (stalls, isA<TimeoutException>()),
        (drips, isA<TimeoutException>()),
        (floods, isA<HttpException>()),
      ]) {
        await expectLater(host(body()).getText(url), throwsA(error));
        await expectLater(
          host(body()).download(url, file, (_, _) {}),
          throwsA(error),
        );
        expect(file.lengthSync(), lessThanOrEqualTo(1000));
      }
      // An error answer isn't read to its end.
      await expectLater(
        host(stalls(), status: 500).getText(url),
        throwsA(isA<HttpException>()),
      );
    });

    test('reads text and files whole', () async {
      final body = [utf8.encode('one '), utf8.encode('two')];
      expect(await host(Stream.fromIterable(body)).getText(url), 'one two');
      final file = File('${tmp.path}/f');
      final seen = <int>[];
      await host(Stream.fromIterable(body))
          .download(url, file, (got, _) => seen.add(got));
      expect((file.readAsStringSync(), seen.last), ('one two', 7));
    });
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
