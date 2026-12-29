import 'dart:convert';

import 'package:app_api/app_api.dart';
import 'package:app_api/brand.dart';

import '../api/engine_app_api.dart' show EngineAppApi;
import '../platform/crash_log.dart';
import '../src/rust/api/diagnostics.dart';
import 'wording.dart';

/// One problem: what the engine kept, or a crash with the steps that led to it.
class Report {
  Report.incident(IncidentDto this.incident)
    : crash = null,
      steps = incident.timeline;
  Report.crash(CrashEntry this.crash, this.steps) : incident = null;

  final IncidentDto? incident;
  final CrashEntry? crash;
  final List<IncidentStepDto> steps;

  String get id => incident == null
      ? 'crash-${crash!.timeMs}-${crash!.kind.replaceAll(' ', '_')}'
      : '${incident!.id}';
  int get at => incident?.at ?? crash!.timeMs;

  ReportCategory get category => switch (incident?.category) {
    null => ReportCategory.crash,
    IncidentCategoryDto.playback => ReportCategory.playback,
    IncidentCategoryDto.recovered => ReportCategory.recovered,
    IncidentCategoryDto.problem => ReportCategory.problem,
  };

  /// About a song, so that what wasn't measured is worth a line.
  bool get _song => incident?.component == 'playback';

  Wording get _wording {
    final i = incident;
    if (i == null) {
      return (
        title: crash!.kind,
        detail: 'The app closed. A crash record says where, not why.',
      );
    }
    if (!_song) {
      return (title: partName(i.component), detail: _sentence(i.message));
    }
    return songProblem(
      i.code,
      // The code covers several errors that waiting doesn't help against.
      error: i.message.contains('extractor outdated')
          ? 'extractor_outdated'
          : i.message.contains('authentication required')
          ? 'auth_required'
          : '',
      source: EngineAppApi.sourceLabel(i.source ?? ''),
      local: i.source == 'local',
    );
  }

  DiagnosticReport get view {
    final i = incident;
    final w = _wording;
    return (
      reportId: id,
      category: category,
      at: at,
      count: i?.count ?? 1,
      title: w.title,
      summary: [w.detail, ?_ending].join(' '),
      facts: _facts,
      timeline: List.unmodifiable([
        for (final s in steps)
          (at: s.at, text: '${partName(s.component)}: ${s.text}'),
      ]),
      technical: List.unmodifiable([
        if (i != null) ...[
          (label: 'Error code', value: i.code),
          (label: 'Component', value: i.component),
          if (_song) ...[
            (label: 'HTTP status', value: _or(i.httpStatus)),
            (
              label: 'Position kept',
              value: switch (i.positionKept) {
                null => _unmeasured,
                true => 'yes',
                false => 'no',
              },
            ),
          ],
          (label: 'Message', value: i.message),
        ],
      ]),
      trace: crash == null ? null : redact(crash!.text).trim(),
    );
  }

  static const _unmeasured = 'not recorded';
  static String _or(Object? v) => v == null ? _unmeasured : '$v';

  /// How it ended, for the summary.
  String? get _ending => switch (incident?.outcome) {
    IncidentOutcomeDto.recovered => 'The app got the music back by itself.',
    IncidentOutcomeDto.failed when (incident!.attempts ?? 0) > 0 =>
      'Trying again didn\'t help.',
    IncidentOutcomeDto.cancelled =>
      'Retrying stopped because you ${incident!.endedBy == 'paused' ? 'paused' : 'chose something else'}.',
    _ => null,
  };

  List<ReportFact> get _facts {
    final i = incident;
    return List.unmodifiable([
      (label: 'Time', value: _local(at)),
      if (i != null && i.count > 1)
        (
          label: 'Happened',
          value: '${i.count} times, last ${_local(i.lastAt)}',
        ),
      if (i != null && _song) ...[
        (label: 'Source', value: EngineAppApi.sourceLabel(i.source ?? '')),
        (label: 'Connection', value: _or(i.connection)),
        (
          label: 'Playback position',
          value: i.positionMs == null
              ? _unmeasured
              : [
                  _clock(i.positionMs!),
                  if (i.durationMs case final d?) _clock(d),
                ].join(' of '),
        ),
        (
          label: 'Recovery',
          value: switch (i.outcome) {
            IncidentOutcomeDto.recovered => 'recovered',
            IncidentOutcomeDto.failed => 'failed',
            IncidentOutcomeDto.cancelled =>
              'cancelled: ${i.endedBy ?? 'by you'}',
            null => _unmeasured,
          },
        ),
        (label: 'Attempts', value: _or(i.attempts)),
        (
          label: 'Took',
          value: i.elapsedMs == null
              ? _unmeasured
              : '${(i.elapsedMs! / 1000).toStringAsFixed(1)} s',
        ),
      ],
    ]);
  }

  /// Stable names and measured values, for tools.
  Map<String, Object?> get json {
    final i = incident;
    final v = view;
    return {
      'id': id,
      'category': category.name,
      'at': _utc(at),
      'title': v.title,
      'summary': v.summary,
      if (i != null) ...{
        'last_at': _utc(i.lastAt),
        'count': i.count,
        'component': i.component,
        'code': i.code,
        'message': i.message,
        'source': i.source,
        'connection': i.connection,
        'position_ms': i.positionMs,
        'duration_ms': i.durationMs,
        'outcome': i.outcome?.name,
        'ended_by': i.endedBy,
        'attempts': i.attempts,
        'elapsed_ms': i.elapsedMs,
        'http_status': i.httpStatus,
        'position_kept': i.positionKept,
      },
      'timeline': [
        for (final s in steps)
          {'at': _utc(s.at), 'component': s.component, 'text': s.text},
      ],
      if (v.trace != null) 'trace': v.trace,
    };
  }
}

/// `couldn't save the queue: disk full` → `Couldn't save the queue: disk full.`
String _sentence(String s) {
  if (s.isEmpty) return s;
  final end = RegExp(r'[.!?…]$').hasMatch(s) ? '' : '.';
  return '${s[0].toUpperCase()}${s.substring(1)}$end';
}

String _two(int n) => '$n'.padLeft(2, '0');

String _clock(int ms) {
  final s = ms ~/ 1000;
  return s >= 3600
      ? '${s ~/ 3600}:${_two(s ~/ 60 % 60)}:${_two(s % 60)}'
      : '${s ~/ 60}:${_two(s % 60)}';
}

String _local(int ms) {
  if (ms == 0) return 'not recorded'; // A damaged record.
  final t = DateTime.fromMillisecondsSinceEpoch(ms);
  return '${t.year}-${_two(t.month)}-${_two(t.day)} '
      '${_two(t.hour)}:${_two(t.minute)}:${_two(t.second)}';
}

String _utc(int ms) =>
    DateTime.fromMillisecondsSinceEpoch(ms, isUtc: true).toIso8601String();

/// `UTC+4`, so that times in a pasted report can be read elsewhere.
String _zone(DateTime t) {
  final m = t.timeZoneOffset.inMinutes;
  final part = m % 60 == 0 ? '' : ':${_two(m.abs() % 60)}';
  return 'UTC${m < 0 ? '-' : '+'}${m.abs() ~/ 60}$part';
}

String bytes(int n) => n >= 1 << 30
    ? '${(n / (1 << 30)).toStringAsFixed(1)} GB'
    : n >= 1 << 20
    ? '${(n / (1 << 20)).toStringAsFixed(1)} MB'
    : '${(n / 1024).ceil()} KB';

/// The readable form. [closings] are ends of the app that weren't a problem, which still
/// help to read the rest.
String reportText({
  required List<Report> reports,
  required List<ReportFact> system,
  required DateTime now,
  List<CrashEntry> closings = const [],
}) {
  final b = StringBuffer()
    ..writeln('$appName diagnostics')
    ..writeln('Made ${_local(now.millisecondsSinceEpoch)} (${_zone(now)})')
    ..writeln();
  void facts(List<ReportFact> list) {
    for (final f in list) {
      b.writeln('${f.label}: ${f.value}');
    }
  }

  facts(system);
  if (reports.isEmpty) b.writeln('\nNo problems recorded.');
  for (final v in reports.map((r) => r.view)) {
    b
      ..writeln('\n== ${_categoryName(v.category)}: ${v.title}')
      ..writeln(v.summary);
    facts(v.facts);
    if (v.timeline.isNotEmpty) {
      b.writeln('What the app did:');
      for (final s in v.timeline) {
        b.writeln('  ${_local(s.at).substring(11)}  ${s.text}');
      }
    }
    if (v.technical.isNotEmpty) b.writeln('Technical details:');
    for (final f in v.technical) {
      b.writeln('  ${f.label}: ${f.value}');
    }
    if (v.trace case final t? when t.isNotEmpty) b.writeln(t);
  }
  if (closings.isNotEmpty) {
    b.writeln('\n== Other times the app closed');
    for (final c in closings) {
      b.writeln('${_local(c.timeMs)}  ${c.kind}');
    }
  }
  return b.toString();
}

String reportJson({
  required List<Report> reports,
  required List<ReportFact> system,
  required DateTime now,
  List<CrashEntry> closings = const [],
}) => const JsonEncoder.withIndent('  ').convert({
  'app': appName,
  'format': 1,
  'made_at': now.toUtc().toIso8601String(),
  'system': {for (final f in system) f.label: f.value},
  'reports': [for (final r in reports) r.json],
  'closings': [
    for (final c in closings) {'at': _utc(c.timeMs), 'kind': c.kind},
  ],
});

String _categoryName(ReportCategory c) => switch (c) {
  ReportCategory.crash => 'Crash',
  ReportCategory.playback => 'Playback error',
  ReportCategory.recovered => 'Recovered by itself',
  ReportCategory.problem => 'Other problem',
};
