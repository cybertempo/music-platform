import 'dart:async';

import 'package:app_api/app_api.dart';

import '../api/engine_app_api.dart' show EngineAppApi;
import '../api/value.dart';
import '../platform/crash_log.dart';
import '../src/rust/api/diagnostics.dart' as rust;
import '../src/rust/api/diagnostics.dart';
import 'report.dart';
import 'wording.dart';

/// What [Diagnostics] needs from the engine; tests use a fake.
abstract interface class DiagnosticsPort {
  Stream<TroubleDto?> trouble();
  Stream<Object?> changes();
  Future<DiagnosticsDto> read();
  Future<List<IncidentStepDto>> stepsBefore(int at);
  Future<StorageDto> storage();
  void report(String component, String code, String message);
  void clear();
  void setLimit(int bytes);
}

class FrbDiagnosticsPort implements DiagnosticsPort {
  const FrbDiagnosticsPort();
  @override
  Stream<TroubleDto?> trouble() => rust.troubleEvents();
  @override
  Stream<Object?> changes() => rust.diagnosticsChanges();
  @override
  Future<DiagnosticsDto> read() => rust.diagnosticsRead();
  @override
  Future<List<IncidentStepDto>> stepsBefore(int at) => rust.stepsBefore(at: at);
  @override
  Future<StorageDto> storage() => rust.storageUsed();
  @override
  void report(String component, String code, String message) =>
      rust.reportProblem(component: component, code: code, message: message);
  @override
  void clear() => rust.clearDiagnostics();
  @override
  void setLimit(int bytes) => rust.setDiagnosticsLimit(bytes: bytes);
}

/// Hands reports to the listener. Both answer false when they cancel.
typedef ShareReport = ({
  Future<bool> Function(String text) copy,
  Future<bool> Function(String name, String text) save,
});

/// What went wrong, for the screens: the song that broke right now, and the reports of
/// everything before. The engine and [crashes] keep them; this puts them into words.
/// Nothing leaves the device unless the listener copies or saves it.
class Diagnostics {
  Diagnostics(
    this._port, {
    required this.crashes,
    required this.share,
    this.facts,
    this.appVersion = '',
    this.engineVersion = '',
    this.settle = const Duration(milliseconds: 300),
    DateTime Function()? now,
  }) : _now = now ?? DateTime.now;

  final DiagnosticsPort _port;
  final CrashLog crashes;
  final ShareReport share;

  /// The device and its system.
  final Future<List<ReportFact>> Function()? facts;
  final String appVersion, engineVersion;
  final DateTime Function() _now;

  /// Trouble comes in bursts. This long after the first change, all are read at once.
  final Duration settle;

  /// A copied report has to fit through the system's clipboard.
  static const maxCopied = 200 * 1024;
  static const minLimit = 128 * 1024, maxLimit = 16 * 1024 * 1024;

  final trouble = Value<PlaybackTrouble?>(null);
  final reports = Value<AvailabilityResult<DiagnosticReports>>(
    const Unsupported(),
  );

  bool _on = false;
  List<Report> _reports = const [];
  List<CrashEntry> _closings = const [];

  /// Crashes don't change while the app runs, except for errors it survives, so they are
  /// read when asked for. Native ones are megabytes: only then with [_detailed].
  List<CrashEntry>? _crashes;
  bool _detailed = false;
  Future<void> _loading = Future.value();
  bool _waiting = false;

  /// [reporting] is the build's switch for the reports. What a broken song shows doesn't
  /// depend on it.
  void start({required bool reporting}) {
    _on = reporting;
    _port.trouble().listen(
      (t) => trouble.set(t == null ? null : troubleView(t)),
      onError: (Object _) => trouble.set(null),
    );
    if (!reporting) return;
    _port.changes().listen((_) => _changed(), onError: (Object _) {});
    unawaited(_changed());
  }

  Future<void> _changed() async {
    if (_waiting) return;
    _waiting = true;
    await Future<void>.delayed(settle);
    _waiting = false;
    await _next(_load).catchError((Object _) {});
  }

  /// Loads run one after the other, so an older one can't overwrite a newer.
  Future<void> _next(Future<void> Function() load) =>
      _loading = _loading.catchError((Object _) {}).then((_) => load());

  /// Reads everything again, with what happened inside native crashes.
  Future<void> refresh() async {
    if (!_on) return;
    await _next(() {
      _crashes = null;
      _detailed = true;
      return _load();
    });
  }

  Future<void> _load() async {
    final kept = await _port.read();
    final all = _crashes ??= await crashes.entries(details: _detailed);
    // Android remembers how the app ended whatever the listener clears here.
    final since = all.where((c) => _after(c, kept.clearedAt));
    _closings = [...since.where((c) => c.expected)];
    _reports = [
      for (final i in kept.incidents) Report.incident(i),
      for (final c in since.where((c) => !c.expected))
        Report.crash(c, await _port.stepsBefore(c.timeMs)),
    ]..sort((a, b) => b.at.compareTo(a.at));
    reports.set(
      Supported((
        reports: List.unmodifiable([for (final r in _reports) r.view]),
        system: List.unmodifiable(await _system()),
        usedBytes: kept.usedBytes,
        limitBytes: kept.limitBytes,
      )),
    );
  }

  Future<List<ReportFact>> _system() async {
    final out = <ReportFact>[
      (
        label: 'App version',
        value: appVersion.isEmpty ? 'test build' : appVersion,
      ),
      (label: 'Engine version', value: engineVersion),
    ];
    // One that can't be read shouldn't cost the report.
    try {
      out.addAll(await facts?.call() ?? const []);
    } on Object {
      out.add((label: 'Device', value: 'not recorded'));
    }
    try {
      final s = await _port.storage();
      out
        ..add((label: 'Streaming cache', value: bytes(s.cache)))
        ..add((label: 'Library and app data', value: bytes(s.appData)))
        ..add((label: 'Saved songs', value: bytes(s.savedMusic)));
    } on Object {
      out.add((label: 'Storage', value: 'not recorded'));
    }
    return out;
  }

  /// A damaged record can lack its time. It counts until the listener clears.
  static bool _after(CrashEntry c, int cleared) =>
      cleared == 0 || c.timeMs > cleared;

  /// The crashes the listener hasn't cleared.
  Future<List<CrashEntry>> crashEntries({bool details = false}) async {
    final all = await crashes.entries(details: details);
    if (!_on) return all;
    final cleared = (await _port.read()).clearedAt;
    return [...all.where((c) => _after(c, cleared))];
  }

  /// A part of the app outside the engine ran into something.
  void report(String component, String code, Object error) {
    try {
      _port.report(component, code, redact('$error'));
    } on Object {
      // Reporting must never be a problem of its own.
    }
  }

  // ---- commands ------------------------------------------------------------------

  /// One report, or all. Null: there is no such report.
  Future<String?> _write(String? id, {bool json = false}) async {
    await refresh();
    final some = id == null ? _reports : _reports.where((r) => r.id == id);
    if (id != null && some.isEmpty) return null;
    final system = switch (reports.current) {
      Supported(:final value) => value.system,
      _ => const <ReportFact>[],
    };
    return (json ? reportJson : reportText)(
      reports: some.toList(),
      system: system,
      now: _now(),
      closings: id == null ? _closings : const [],
    );
  }

  /// One report, or all, short enough to copy. Null: there is no such report.
  Future<String?> text([String? id]) async {
    final text = await _write(id);
    return text != null && text.length > maxCopied
        ? '${text.substring(0, maxCopied)}\n[cut; export the report for all of it]'
        : text;
  }

  Future<Reply> copy(String? id) => _answer(() async {
    final t = await text(id);
    if (t == null) return const Rejected(ErrorCode.not_found);
    return _done(await share.copy(t));
  });

  Future<Reply> export(String? id, ReportFormat format) => _answer(() async {
    final json = format == ReportFormat.json;
    final text = await _write(id, json: json);
    if (text == null) return const Rejected(ErrorCode.not_found);
    final day = _now().toIso8601String().substring(0, 10);
    return _done(
      await share.save(
        'xendale-diagnostics-$day.${json ? 'json' : 'txt'}',
        text,
      ),
    );
  });

  Future<Reply> clear() => _answer(() async {
    _port.clear();
    crashes.clear();
    await refresh();
    return const Ack();
  });

  Future<Reply> setLimit(int bytes) => _answer(() async {
    if (bytes < minLimit || bytes > maxLimit) {
      return const Rejected(ErrorCode.invalid);
    }
    _port.setLimit(bytes);
    await refresh();
    return const Ack();
  });

  Reply _done(bool shared) =>
      shared ? const Ack() : const Rejected(ErrorCode.cancelled);

  Future<Reply> _answer(Future<Reply> Function() f) async {
    if (!_on) return const Rejected(ErrorCode.unsupported);
    try {
      return await f();
    } on Object catch (e) {
      return Rejected(ErrorCode.internal, '$e');
    }
  }
}

/// What to say about a song that broke, and which buttons help.
PlaybackTrouble troubleView(TroubleDto t) {
  final source = EngineAppApi.sourceLabel(t.source);
  final local = t.source == 'local';
  final w = songProblem(
    t.code,
    error: t.error.kind,
    source: source,
    local: local,
  );
  final failed = t.state == TroubleStateDto.failed;
  final retry = !failed || worthRetrying(t.code);
  return (
    state: switch (t.state) {
      TroubleStateDto.reconnecting => TroubleState.reconnecting,
      TroubleStateDto.waitingForConnection => TroubleState.waitingForConnection,
      TroubleStateDto.waitingForProvider => TroubleState.waitingForProvider,
      TroubleStateDto.failed => TroubleState.failed,
    },
    attempt: t.attempt,
    attempts: t.attempts,
    nextTryAt: t.nextAt,
    errorCode: EngineAppApi.codeOf(t.error),
    title: switch (t.state) {
      TroubleStateDto.reconnecting => 'Reconnecting…',
      TroubleStateDto.waitingForConnection => 'Waiting for a connection…',
      TroubleStateDto.waitingForProvider => 'Waiting for $source…',
      TroubleStateDto.failed => w.title,
    },
    detail: switch (t.state) {
      TroubleStateDto.reconnecting => 'Attempt ${t.attempt} of ${t.attempts}',
      TroubleStateDto.waitingForConnection =>
        'The song goes on when this device is online again.',
      TroubleStateDto.waitingForProvider =>
        'It asked for a pause. The song goes on after that.',
      TroubleStateDto.failed => w.detail,
    },
    actions: List.unmodifiable([
      if (local && failed && t.code == 'gone') TroubleAction.rescan,
      if (retry) TroubleAction.retry,
      if (failed && t.code == 'blocked') TroubleAction.openInYouTube,
      TroubleAction.skip,
      if (t.incident != null) TroubleAction.details,
    ]),
    reportId: t.incident?.toString(),
  );
}
