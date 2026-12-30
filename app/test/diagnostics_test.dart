import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:app_api/app_api.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/diagnostics/diagnostics.dart';
import 'package:music_app/diagnostics/report.dart';
import 'package:music_app/platform/connection.dart';
import 'package:music_app/platform/crash_log.dart';
import 'package:music_app/src/rust/api/diagnostics.dart';
import 'package:music_app/src/rust/api/dto.dart';

class FakePort implements DiagnosticsPort {
  final trouble$ = StreamController<TroubleDto?>.broadcast();
  final changes$ = StreamController<int>.broadcast();
  var incidents = <IncidentDto>[];
  var clearedAt = 0, reads = 0, limit = 1 << 20;
  final reported = <String>[];

  @override
  Stream<TroubleDto?> trouble() => trouble$.stream;
  @override
  Stream<Object?> changes() => changes$.stream;
  @override
  Future<DiagnosticsDto> read() async {
    reads++;
    return DiagnosticsDto(
      incidents: incidents,
      usedBytes: 100,
      limitBytes: limit,
      clearedAt: clearedAt,
    );
  }

  @override
  Future<List<IncidentStepDto>> stepsBefore(int at) async => [
    IncidentStepDto(at: at - 1, component: 'playback', text: 'playing'),
  ];
  @override
  Future<StorageDto> storage() async =>
      const StorageDto(cache: 2048, appData: 3 << 20, savedMusic: 0);
  @override
  void report(String component, String code, String message) =>
      reported.add('$component/$code/$message');
  @override
  void clear() {
    incidents = [];
    clearedAt = 1 << 50;
  }

  @override
  void setLimit(int bytes) => limit = bytes;
}

IncidentDto incident({
  int id = 7,
  int at = 5000,
  String component = 'playback',
  String code = 'network',
  String message = 'tcp: connection refused',
  IncidentCategoryDto category = IncidentCategoryDto.playback,
  IncidentOutcomeDto? outcome = IncidentOutcomeDto.failed,
  String? endedBy,
  int? httpStatus,
}) => IncidentDto(
  id: id,
  at: at,
  lastAt: at,
  count: 1,
  category: category,
  component: component,
  code: code,
  message: message,
  source: 'ytmusic',
  connection: 'Wi-Fi + VPN',
  positionMs: 83000,
  durationMs: 200000,
  outcome: outcome,
  endedBy: endedBy,
  attempts: 4,
  elapsedMs: 17250,
  httpStatus: httpStatus,
  positionKept: true,
  timeline: [IncidentStepDto(at: at, component: 'playback', text: 'try 1')],
);

TroubleDto trouble(
  TroubleStateDto state, {
  String code = 'network',
  String kind = 'network',
  String source = 'ytmusic',
  int? incident,
}) => TroubleDto(
  state: state,
  attempt: 2,
  attempts: 4,
  code: code,
  error: BridgeError(kind: kind, message: '', retryable: true),
  source: source,
  incident: incident,
);

void main() {
  late Directory dir;
  late FakePort port;
  late CrashLog crashes;
  late Diagnostics d;
  String? copied;
  (String, String)? saved;
  var accept = true;

  setUp(() async {
    dir = await Directory.systemTemp.createTemp('diagnostics');
    port = FakePort();
    crashes = CrashLog(dir, android: false);
    accept = true;
    copied = saved = null;
    d = Diagnostics(
      port,
      crashes: crashes,
      share: (
        copy: (t) async {
          copied = t;
          return accept;
        },
        save: (n, t) async {
          saved = (n, t);
          return accept;
        },
      ),
      facts: () async => [(label: 'Device', value: 'Phone')],
      engineVersion: '0.1.0',
      settle: const Duration(milliseconds: 10),
    );
  });
  tearDown(() => dir.delete(recursive: true));

  DiagnosticReports shown() =>
      (d.reports.current as Supported<DiagnosticReports>).value;

  test('a report says what was measured and what was not', () {
    final v = Report.incident(incident()).view;
    expect(v.title, 'Connection interrupted');
    expect(v.summary, contains('Trying again didn\'t help.'));
    final facts = {for (final f in v.facts) f.label: f.value};
    expect(facts['Connection'], 'Wi-Fi + VPN');
    expect(facts['Playback position'], '1:23 of 3:20');
    expect(facts['Attempts'], '4');
    expect(facts['Took'], '17.3 s');
    final technical = {for (final f in v.technical) f.label: f.value};
    expect(technical['HTTP status'], 'not recorded');
    expect(technical['Error code'], 'network');
    expect(v.timeline.single.text, 'Playback: try 1');
  });

  test('a cancelled try says who stopped it', () {
    final v = Report.incident(
      incident(outcome: IncidentOutcomeDto.cancelled, endedBy: 'paused'),
    ).view;
    expect(v.summary, endsWith('Retrying stopped because you paused.'));
  });

  test('a problem elsewhere names the part of the app', () {
    final v = Report.incident(
      incident(
        component: 'library',
        code: 'couldnt_save_the_queue',
        message: 'couldn\'t save the queue: disk full',
        category: IncidentCategoryDto.problem,
        outcome: null,
      ),
    ).view;
    expect(v.title, 'Library');
    expect(v.summary, 'Couldn\'t save the queue: disk full.');
    expect(v.facts.map((f) => f.label), ['Time']);
  });

  test('crashes and incidents are listed together, newest first', () async {
    crashes.record(StateError('boom'), StackTrace.empty);
    port.incidents = [incident()];
    d.start(reporting: true);
    await d.refresh();
    expect(shown().reports.map((r) => r.category), [
      ReportCategory.crash,
      ReportCategory.playback,
    ]);
    expect(shown().reports.first.trace, contains('boom'));
    expect(shown().reports.first.timeline.single.text, contains('playing'));
    expect(shown().system, contains((label: 'Streaming cache', value: '2 KB')));
    expect(
      shown().system,
      contains((label: 'App version', value: 'test build')),
    );
  });

  test('changes are picked up, several at once with one read', () async {
    d.start(reporting: true);
    await Future<void>.delayed(const Duration(milliseconds: 50));
    final before = port.reads;
    port.incidents = [incident()];
    port.changes$
      ..add(1)
      ..add(2)
      ..add(3);
    await Future<void>.delayed(const Duration(milliseconds: 50));
    expect(shown().reports, hasLength(1));
    expect(port.reads - before, 1);
  });

  test('copy, export as text and JSON, one or all, and cancel', () async {
    port.incidents = [incident(), incident(id: 8, code: 'blocked')];
    d.start(reporting: true);
    expect(await d.copy(null), isA<Ack>());
    expect(copied, contains('Playback error: Connection interrupted'));
    expect(copied, contains('YouTube Music is blocking this network'));
    expect(copied, contains('Device: Phone'));

    expect(await d.export('8', ReportFormat.json), isA<Ack>());
    expect(saved!.$1, endsWith('.json'));
    final json = jsonDecode(saved!.$2) as Map<String, Object?>;
    final only = (json['reports'] as List).single as Map<String, Object?>;
    expect(only['code'], 'blocked');
    expect(only['position_ms'], 83000);

    accept = false;
    final no = await d.export(null, ReportFormat.text);
    expect((no as Rejected).reason, ErrorCode.cancelled);
    final gone = await d.copy('999');
    expect((gone as Rejected).reason, ErrorCode.not_found);
  });

  test('damaged crash records are listed, each under its own ID', () async {
    for (final f in ['rust-last.txt', 'jvm-last.txt']) {
      File('${dir.path}/$f').writeAsStringSync('time=5\nx');
    }
    d.start(reporting: true);
    await d.refresh();
    expect(shown().reports.map((r) => r.reportId).toSet(), hasLength(2));
  });

  test('clearing forgets the reports and the crashes', () async {
    crashes.record(StateError('boom'), StackTrace.empty);
    port.incidents = [incident()];
    d.start(reporting: true);
    expect(await d.clear(), isA<Ack>());
    expect(shown().reports, isEmpty);
    expect(await d.crashEntries(), isEmpty);
  });

  test('the limit stays within what is allowed', () async {
    d.start(reporting: true);
    expect((await d.setLimit(5) as Rejected).reason, ErrorCode.invalid);
    expect(await d.setLimit(2 << 20), isA<Ack>());
    expect(shown().limitBytes, 2 << 20);
  });

  test('without the feature there are no reports, but songs still explain '
      'themselves', () async {
    d.start(reporting: false);
    port.trouble$.add(trouble(TroubleStateDto.reconnecting));
    await pumpEventQueue();
    expect(d.reports.current, isA<Unsupported<DiagnosticReports>>());
    expect((await d.copy(null) as Rejected).reason, ErrorCode.unsupported);
    expect(d.trouble.current!.title, 'Reconnecting…');
    expect(port.reads, 0);
    port.trouble$.add(null);
    await pumpEventQueue();
    expect(d.trouble.current, isNull);
  });

  test('a broken song offers only what can help', () {
    final trying = troubleView(trouble(TroubleStateDto.reconnecting));
    expect(trying.detail, 'Attempt 2 of 4');
    expect(trying.actions, [TroubleAction.retry, TroubleAction.skip]);

    final failed = troubleView(trouble(TroubleStateDto.failed, incident: 3));
    expect(failed.title, 'Connection interrupted');
    expect(failed.reportId, '3');
    expect(failed.actions, [
      TroubleAction.retry,
      TroubleAction.skip,
      TroubleAction.details,
    ]);

    final removed = troubleView(
      trouble(TroubleStateDto.failed, code: 'gone', kind: 'unavailable'),
    );
    expect(removed.title, 'Song unavailable');
    expect(removed.actions, [TroubleAction.skip]);

    final blocked = troubleView(
      trouble(TroubleStateDto.failed, code: 'blocked'),
    );
    expect(blocked.actions, [
      TroubleAction.retry,
      TroubleAction.openInYouTube,
      TroubleAction.skip,
    ]);

    final file = troubleView(
      trouble(
        TroubleStateDto.failed,
        code: 'gone',
        kind: 'not_found',
        source: 'local',
      ),
    );
    expect(file.title, 'File not found');
    expect(file.actions, [TroubleAction.rescan, TroubleAction.skip]);
  });

  test('a part of the app reports without links or files', () {
    d.report(
      'updates',
      'x',
      'https://a.example/b?token=1 to /storage/emulated/0/Music/My Song.mp3',
    );
    expect(port.reported, ['updates/x/https://a.example/… to <file>']);
  });

  test('links and personal files are left out, places in the code are not', () {
    expect(
      redact(
        "Cannot open file, path = '/storage/emulated/0/Music/A b.mp3' (x)",
      ),
      "Cannot open file, path = '<file>' (x)",
    );
    expect(redact(r'C:\Users\Sam\Music\a.mp3'), '<file>');
    expect(redact('/Users/sam/a b.flac'), '<file>');
    const code = 'at /home/runner/.cargo/registry/src/tokio/lib.rs:10';
    expect(redact(code), code);
  });

  group('the network on a computer', () {
    test('is asked for again while there is none', () async {
      var cards = <String>[];
      final heard = <DeviceConnection>[];
      final w = ConnectionWatcher(
        heard.add,
        android: false,
        cards: () async => cards,
        every: const Duration(milliseconds: 10),
      );
      addTearDown(w.dispose);
      await w.start();
      expect(heard.last.online, isFalse);
      cards = ['eth0'];
      await Future<void>.delayed(const Duration(milliseconds: 100));
      expect(heard.last.online, isTrue);
      final n = heard.length;
      await Future<void>.delayed(const Duration(milliseconds: 50));
      expect(heard, hasLength(n), reason: 'no need to ask any more');
    });

    test('is unknown when it can\'t be read', () async {
      final heard = <DeviceConnection>[];
      final w = ConnectionWatcher(
        heard.add,
        android: false,
        cards: () async => throw const FileSystemException('no'),
      );
      await w.check();
      expect(heard.single.online, isNull);
    });

    test('tells data saver about limited networks, not about none', () async {
      TestWidgetsFlutterBinding.ensureInitialized();
      final messenger =
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
      Map<String, Object> now = {
        'online': true,
        'kind': 'mobile data',
        'limited': true,
      };
      messenger.setMockMethodCallHandler(
        ConnectionWatcher.channel,
        (_) async => now,
      );
      addTearDown(
        () =>
            messenger.setMockMethodCallHandler(ConnectionWatcher.channel, null),
      );
      final heard = <DeviceConnection>[];
      final limited = <bool>[];
      final w = ConnectionWatcher(heard.add, android: true);
      addTearDown(w.dispose);
      w.changes.listen(limited.add);
      expect(await w.onMobileData(), isTrue);
      Future<void> change(Map<String, Object> c) async {
        now = c;
        await messenger.handlePlatformMessage(
          ConnectionWatcher.channel.name,
          const StandardMethodCodec().encodeMethodCall(
            MethodCall('changed', c),
          ),
          (_) {},
        );
      }

      await w.start();
      await change({'online': false, 'kind': 'none'});
      await change({'online': false, 'kind': 'none + VPN', 'limited': false});
      await change({'online': true, 'kind': 'Wi-Fi', 'limited': false});
      await change({'online': true, 'kind': 'Wi-Fi + VPN', 'limited': false});
      expect(limited, [true, false]);
      expect(heard.map((c) => c.kind), [
        'mobile data',
        'none',
        'none + VPN',
        'Wi-Fi',
        'Wi-Fi + VPN',
      ]);
    });
  });
}
