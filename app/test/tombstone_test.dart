import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/platform/crash_log.dart';
import 'package:music_app/platform/tombstone.dart';

// ---- writing the protobuf Android writes ------------------------------------

List<int> varint(int v) {
  final out = <int>[];
  do {
    final low = v & 0x7f;
    v = v >>> 7;
    out.add(v == 0 ? low : low | 0x80);
  } while (v != 0);
  return out;
}

List<int> num_(int field, int v) => [...varint(field << 3), ...varint(v)];
List<int> bytes(int field, List<int> v) => [
  ...varint(field << 3 | 2),
  ...varint(v.length),
  ...v,
];
List<int> str(int field, String v) => bytes(field, utf8.encode(v));

List<int> frame(int pc, String file, {String? fn}) => bytes(4, [
  ...num_(1, pc),
  if (fn != null) ...[...str(4, fn), ...num_(5, 28)],
  ...str(6, file),
  ...num_(7, 0x4000),
  ...str(8, 'abc123'),
]);

List<int> thread(int tid, String name, List<List<int>> frames) => bytes(16, [
  ...num_(1, tid),
  ...bytes(2, [
    ...num_(1, tid),
    ...str(2, name),
    ...bytes(3, [...str(1, 'x0'), ...num_(2, -1)]),
    for (final f in frames) ...f,
  ]),
]);

/// Like the 2026-12-28 report: over 16 KB of idle threads before the one that
/// crashed.
Uint8List tombstone() => Uint8List.fromList([
  ...str(2, 'OnePlus/test'),
  ...num_(5, 24949),
  ...num_(6, 8500),
  ...bytes(10, [
    ...num_(1, 11),
    ...str(2, 'SIGSEGV'),
    ...num_(3, 1),
    ...str(4, 'SEGV_MAPERR'),
    ...num_(8, 1),
    ...num_(9, 0x7ade001010),
  ]),
  for (var i = 0; i < 60; i++)
    ...thread(24950 + i, 'io.worker.$i', [
      for (var j = 0; j < 8; j++)
        frame(
          0x100,
          '/apex/com.android.runtime/lib64/bionic/libc.so',
          fn: 'syscall',
        ),
    ]),
  ...thread(8500, 'AudioTrack', [
    frame(0x1234, '/data/app/x/base.apk!libmpv.so'),
    frame(
      0x9,
      '/system/lib64/libaudioclient.so',
      fn: 'android::AudioTrack::x()',
    ),
  ]),
  ...bytes(17, [
    ...num_(1, 0x7ade001000),
    ...num_(2, 0x7ade002000),
    ...str(7, '[anon:scudo]'),
  ]),
  ...bytes(18, [
    ...str(1, 'main'),
    ...bytes(2, [
      ...str(1, '12-28 22:20:25'),
      ...num_(3, 8500),
      ...str(5, 'mpv'),
      ...str(6, 'opening https://rr3.googlevideo.com/videoplayback?sig=SECRET'),
    ]),
  ]),
]);

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test(
    'the thread that crashed comes first, whatever its place in the file',
    () {
      final raw = tombstone();
      expect(raw.length, greaterThan(16 * 1024));
      final text = tombstoneText(raw)!;
      final lines = text.split('\n');
      expect(
        lines.first,
        'signal 11 (SIGSEGV), code 1 (SEGV_MAPERR), fault address 0x7ade001010',
      );
      expect(text, contains('fault address is in: [anon:scudo] +0x10'));
      final at = lines.indexOf('crashed thread: AudioTrack (8500)');
      expect(at, inInclusiveRange(1, 5));
      expect(
        lines[at + 1],
        '  #00 pc 0x1234 /data/app/x/base.apk!libmpv.so (offset 0x4000) (BuildId: abc123)',
      );
      expect(lines[at + 2], contains('(android::AudioTrack::x()+28)'));
      expect(text, contains('x0=0xffffffffffffffff'));
      expect(text, contains('other threads (60)'));
    },
  );

  test('a record cut short says that the crashed thread is missing', () {
    final text = tombstoneText(
      Uint8List.sublistView(tombstone(), 0, 16 * 1024),
    )!;
    expect(text, contains('fault address 0x7ade001010'));
    expect(text, contains('crashed thread: 8500 (not in this record)'));
  });

  test('damaged or foreign bytes never throw', () {
    expect(tombstoneText(Uint8List(0)), isNull);
    expect(
      tombstoneText(Uint8List.fromList(utf8.encode('----- pid 1 at x -----'))),
      isNull,
    );
    final raw = tombstone();
    for (var cut = 0; cut < raw.length; cut += 97) {
      tombstoneText(Uint8List.sublistView(raw, 0, cut));
    }
    for (var i = 0; i < 400; i++) {
      tombstoneText(Uint8List.fromList(raw)..[i] ^= 0xff);
    }
  });

  test('every kind of exit is reported; closing on purpose is not a crash', () {
    expect(exitKind('low_memory'), contains('memory'));
    expect(exitKind('resource_use'), contains('battery'));
    expect(exitKind('something new'), 'Closed by the phone');
  });

  test('the report reads a native crash through the host', () async {
    final asked = <String>[];
    const channel = MethodChannel('dev.cybertempo.xendale/crash');
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(channel, (call) async {
          asked.add(call.method);
          if (call.method == 'tombstone') return tombstone();
          return [
            for (final (kind, ms, importance) in [
              ('native', 4, 125),
              ('low_memory', 3, 125),
              ('low_memory', 2, 400),
              ('user', 1, 100),
            ])
              {
                'importance': importance,
                'timeMs': ms,
                'kind': kind,
                'reason': 5,
                'pssKb': 204800,
              },
          ];
        });
    final log = CrashLog(Directory('/nonexistent-crash-dir'), android: true);
    final quick = await log.entries();
    expect(quick.map((e) => e.expected), [false, false, true, true]);
    expect(asked, ['recentExits'], reason: 'nothing heavy at start');

    final report = crashReport(
      entries: await log.entries(details: true),
      appVersion: '0.1.1',
      os: 'android',
      now: DateTime.utc(2026),
    );
    expect(report, contains('crashed thread: AudioTrack (8500)'));
    expect(report, contains('memory 200 MB'));
    expect(report, contains('ran low on memory'));
    expect(report, contains('https://rr3.googlevideo.com/…'));
    expect(report, isNot(contains('SECRET')));
  });
}
