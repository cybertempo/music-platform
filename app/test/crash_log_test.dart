import 'dart:io';

import 'package:app_api/brand.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/platform/crash_log.dart';

void main() {
  test('stream links keep only their site', () {
    expect(
      redact(
        'GET https://rr3.googlevideo.com/videoplayback?sig=SECRET&x=1 failed',
      ),
      'GET https://rr3.googlevideo.com/… failed',
    );
    expect(redact('see https://lrclib.net'), 'see https://lrclib.net');
    expect(redact('no links here'), 'no links here');
  });

  test('the report lists entries newest first, redacted and capped', () {
    final r = crashReport(
      entries: const [
        CrashEntry(
          kind: 'Engine error',
          timeMs: 0,
          text: 'at https://x.example/a?token=abc',
        ),
      ],
      appVersion: '0.1.0',
      os: 'android 16',
      now: DateTime.utc(2026, 12, 22),
    );
    expect(r, contains('$appName crash report'));
    expect(r, contains('app 0.1.0 · android 16'));
    expect(r, contains('== Engine error · 1970-01-01T00:00:00.000Z'));
    expect(r, contains('https://x.example/…'));
    expect(r, isNot(contains('token=abc')));
    final long = crashReport(
      entries: [CrashEntry(kind: 'App error', timeMs: 0, text: 'x' * 100000)],
      appVersion: '',
      os: '',
      now: DateTime.utc(2026),
    );
    expect(long.length, lessThan(48 * 1024 + 10));
    expect(long, endsWith('[cut]'));
  });

  test('recorded errors and engine files come back as entries', () async {
    final dir = await Directory.systemTemp.createTemp('crash');
    addTearDown(() => dir.delete(recursive: true));
    final log = CrashLog(dir);
    log.record(StateError('boom'), StackTrace.current);
    File('${dir.path}/rust-last.txt').writeAsStringSync('time=5\npanic at x');
    File('${dir.path}/jvm-last.txt').writeAsStringSync('not a record');
    final e = await log.entries();
    expect(
      {for (final x in e) x.kind},
      {'App error', 'Android error', 'Engine error'},
    );
    String text(String kind) => e.firstWhere((x) => x.kind == kind).text;
    expect(text('App error'), contains('boom'));
    expect(text('Android error'), 'Record damaged.\nnot a record');
    log.clear();
    expect(await log.entries(), isEmpty);
  });

  test('a damaged record does not hide the others', () async {
    final dir = await Directory.systemTemp.createTemp('crash');
    addTearDown(() => dir.delete(recursive: true));
    File file(String name) => File('${dir.path}/$name');
    file('dart-last.txt').writeAsStringSync('time=3000\nBad state');
    // Valid up to one broken letter.
    file('rust-last.txt').writeAsBytesSync([
      ...'time=2000\npanic '.codeUnits,
      0xff,
      ...' at x.rs'.codeUnits,
    ]);
    file('jvm-last.txt').writeAsStringSync(''); // Cut off at once.
    file('playback.txt').writeAsBytesSync([
      ...'1000 cut '.codeUnits,
      0xc3,
      ...'\n1500 gave up\n'.codeUnits,
    ]);
    final found = {
      for (final e in await CrashLog(dir, android: false).entries())
        e.kind: e.text,
    };
    expect(found['App error'], 'Bad state');
    expect(found['Engine error'], 'panic \u{fffd} at x.rs');
    expect(found['Android error'], startsWith('Record damaged.'));
    expect(found['Playback problems'], contains('gave up'));
  });

  test(
    'a record that cannot be read is mentioned, a huge one is cut',
    () async {
      final dir = await Directory.systemTemp.createTemp('crash');
      addTearDown(() => dir.delete(recursive: true));
      Directory('${dir.path}/rust-last.txt').createSync();
      Link('${dir.path}/jvm-last.txt').createSync('/proc/self/mem');
      File('${dir.path}/dart-last.txt')
          .writeAsStringSync('time=3000\n${'x' * (1024 * 1024)}');
      final found = {
        for (final e in await CrashLog(dir, android: false).entries())
          e.kind: e.text,
      };
      expect(found['App error']!.length, lessThan(64 * 1024));
      expect(found['Android error'], startsWith('Record unreadable'));
    },
    skip: !Platform.isLinux,
  );

  TestWidgetsFlutterBinding.ensureInitialized();
  test(
    'one odd record from Android does not hide the crash after it',
    () async {
      final dir = await Directory.systemTemp.createTemp('crash');
      addTearDown(() => dir.delete(recursive: true));
      const channel = MethodChannel('dev.cybertempo.xendale/crash');
      final messenger =
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
      messenger.setMockMethodCallHandler(
        channel,
        (_) async => [
          {'timeMs': 'odd', 'kind': 'native'},
          {'timeMs': 5000, 'kind': 'native', 'description': 'SIGSEGV'},
        ],
      );
      addTearDown(() => messenger.setMockMethodCallHandler(channel, null));
      final e = await CrashLog(dir, android: true).entries();
      expect(e, hasLength(2));
      expect(e.first.text, contains('SIGSEGV'));
      expect(e.last.text, startsWith('Record unreadable'));
    },
  );

  test('playback problems are in the report but are not crashes', () async {
    final dir = await Directory.systemTemp.createTemp('crash');
    addTearDown(() => dir.delete(recursive: true));
    File('${dir.path}/playback.txt').writeAsStringSync(
      '1000 Network at 1:23: tcp: refused [mobile data]\nbroken line\n2000 gave up: x\n',
    );
    final log = CrashLog(dir);
    final e = (await log.entries()).single;
    expect(e.expected, isTrue);
    expect(e.text.split('\n'), [
      '1970-01-01T00:00:02.000Z gave up: x',
      '1970-01-01T00:00:01.000Z Network at 1:23: tcp: refused [mobile data]',
    ]);
    log.clear();
    expect(await log.entries(), isEmpty);
  });

  test('a report with no crashes says so', () {
    final r = crashReport(
      entries: const [],
      appVersion: '',
      os: '',
      now: DateTime.utc(2026),
    );
    expect(r, contains('No crashes recorded.'));
  });
}
