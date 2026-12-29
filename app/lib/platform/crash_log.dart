import 'dart:convert';
import 'dart:io';

import 'package:app_api/brand.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'tombstone.dart';

/// Keeps what the app needs for a crash report, on the device only:
/// Dart errors (written here), Rust panics (written by the engine), Java crashes
/// and Android's own record of why the app last closed (from the host).
/// Nothing is sent anywhere. The listener copies the report and pastes it
/// themselves.
class CrashLog {
  CrashLog(this.dir, {bool? android})
    : _android = android ?? Platform.isAndroid;

  final bool _android;

  /// `<app support>/crash`, shared with the engine and the Android host.
  final Directory dir;

  static const _channel = MethodChannel('dev.cybertempo.xendale/crash');
  static const maxEntry = 16 * 1024;

  File get _dart => File('${dir.path}/dart-last.txt');

  /// Records uncaught Dart errors; Flutter's own handling still runs.
  void install() {
    final previous = FlutterError.onError;
    FlutterError.onError = (details) {
      record(details.exception, details.stack);
      previous?.call(details);
    };
    final platform = PlatformDispatcher.instance.onError;
    PlatformDispatcher.instance.onError = (error, stack) {
      record(error, stack);
      return platform?.call(error, stack) ?? false;
    };
  }

  void record(Object error, StackTrace? stack) {
    try {
      dir.createSync(recursive: true);
      final text =
          'time=${DateTime.now().millisecondsSinceEpoch}\n$error\n${stack ?? ''}';
      _dart.writeAsStringSync(
        text.length > maxEntry ? text.substring(0, maxEntry) : text,
      );
    } on Object {
      // Never let the recorder hide the error.
    }
  }

  /// Everything recorded, newest first. [details] adds what happened inside
  /// native crashes: megabytes to read, so only for the report, not every start.
  Future<List<CrashEntry>> entries({bool details = false}) async {
    final out = <CrashEntry>[];
    for (final (name, kind) in const [
      ('dart-last.txt', 'App error'),
      ('rust-last.txt', 'Engine error'),
      ('jvm-last.txt', 'Android error'),
    ]) {
      final e = await _read(File('${dir.path}/$name'), kind);
      if (e != null) out.add(e);
    }
    final playback = await playbackProblems(File('${dir.path}/playback.txt'));
    if (playback != null) out.add(playback);
    if (_android) {
      try {
        final exits =
            await _channel.invokeListMethod<Map<Object?, Object?>>(
              'recentExits',
            ) ??
            const [];
        for (final x in exits) {
          try {
            out.add(await _exit(x, details: details));
          } on Object catch (e) {
            // One that can't be read must not hide the others.
            out.add(
              CrashEntry(
                kind: exitKind(null),
                timeMs: 0,
                text: 'Record unreadable (${e.runtimeType}).',
              ),
            );
          }
        }
      } on Object {
        // Older Android, or the host isn't there: only the files above.
      }
    }
    out.sort((a, b) => b.timeMs.compareTo(a.timeMs));
    return out;
  }

  /// What one of the files says. If it can't be read, the entry says that: the others
  /// still count, and a crash must not look as if it never happened.
  static Future<CrashEntry?> _read(File f, String kind) async {
    var changed = 0;
    try {
      if (!await f.exists()) return null;
      changed = (await f.lastModified()).millisecondsSinceEpoch;
      final text = await _start(f);
      return CrashEntry.parse(kind, text) ??
          CrashEntry(
            kind: kind,
            timeMs: changed,
            text: 'Record damaged.\n$text',
          );
    } on Object catch (e) {
      return CrashEntry(
        kind: kind,
        timeMs: changed,
        text: 'Record unreadable (${e.runtimeType}).',
      );
    }
  }

  Future<CrashEntry> _exit(
    Map<Object?, Object?> x, {
    required bool details,
  }) async {
    final ms = (x['timeMs'] as num?)?.toInt() ?? 0;
    return CrashEntry(
      kind: exitKind(x['kind'] as String?),
      timeMs: ms,
      expected: _isExpected(x),
      text: [
        if (x['description'] case final String d) d,
        _exitFacts(x),
        if (x['trace'] case final String t) t,
        if (details && x['kind'] == 'native') await _tombstone(ms),
      ].join('\n'),
    );
  }

  /// Ends of the app that aren't a problem: the listener closed or updated it, or
  /// Android cleared it away while it sat unused in the background.
  static bool _isExpected(Map<Object?, Object?> x) => switch (x['kind']) {
    'exit_self' || 'user' || 'user_stopped' || 'app_updated' => true,
    'java' || 'native' || 'not_responding' || 'start_failed' => false,
    _ => (x['importance'] as num? ?? 0) >= _importanceCached,
  };

  /// ActivityManager.RunningAppProcessInfo.IMPORTANCE_CACHED: not playing, not shown.
  static const _importanceCached = 400;

  /// What happened inside a native crash. The report must say when that is
  /// missing, or an incomplete one reads as a complete one.
  Future<String> _tombstone(int timeMs) async {
    try {
      final bytes = await _channel.invokeMethod<Uint8List>('tombstone', {
        'timeMs': timeMs,
      });
      if (bytes == null) return 'Android kept no details of this crash.';
      final text =
          tombstoneText(bytes) ?? 'Details unreadable (${bytes.length} bytes).';
      // The crashed thread comes first, so a cut costs only the idle ones, and
      // earlier crashes still fit in the report.
      return text.length > maxEntry ? text.substring(0, maxEntry) : text;
    } on Object catch (e) {
      return 'Details unavailable: $e';
    }
  }

  /// Numbers that tell a low-memory or battery kill from a crash.
  static String _exitFacts(Map<Object?, Object?> x) {
    int n(String k) => (x[k] as num?)?.toInt() ?? 0;
    return 'reason ${n('reason')}, status ${n('status')}, '
        'importance ${n('importance')}, '
        'memory ${n('pssKb') ~/ 1024} MB (resident ${n('rssKb') ~/ 1024} MB)';
  }

  /// Forget everything recorded (after the listener has shared it).
  void clear() {
    for (final n in const [
      'dart-last.txt',
      'rust-last.txt',
      'jvm-last.txt',
      'playback.txt',
    ]) {
      try {
        File('${dir.path}/$n').deleteSync();
      } on Object {
        // Already gone.
      }
    }
  }
}

/// Why Android says the app's process ended (see CrashChannel.kt).
String exitKind(String? kind) => switch (kind) {
  'java' => 'Closed unexpectedly',
  'native' => 'Closed unexpectedly (native crash)',
  'not_responding' => 'Stopped responding',
  'low_memory' => 'Closed by Android: the phone ran low on memory',
  'resource_use' => 'Closed by Android: too much battery or processor use',
  'signal' => 'Closed by the phone (killed)',
  'dependency_died' => 'Closed by Android: something it relied on stopped',
  'start_failed' => 'Failed to start',
  'exit_self' => 'Closed itself',
  'permission_change' => 'Closed by Android: a permission changed',
  'user' || 'user_stopped' => 'Closed by you',
  'freezer' => 'Closed by Android while paused in the background',
  'app_updated' => 'Closed to install an update',
  _ => 'Closed by the phone',
};

@immutable
class CrashEntry {
  const CrashEntry({
    required this.kind,
    required this.timeMs,
    required this.text,
    this.expected = false,
  });
  final String kind;
  final int timeMs;
  final String text;

  /// Closed on purpose: worth a line in the report, not shown as a crash.
  final bool expected;

  /// Files written as `time=<ms>` on the first line, then the details.
  static CrashEntry? parse(String kind, String raw) {
    final nl = raw.indexOf('\n');
    final first = nl < 0 ? raw : raw.substring(0, nl);
    if (!first.startsWith('time=')) return null;
    final ms = int.tryParse(first.substring(5)) ?? 0;
    return CrashEntry(
      kind: kind,
      timeMs: ms,
      text: nl < 0 ? '' : raw.substring(nl + 1),
    );
  }
}

/// The first part of [f], more than is ever written there. Damaged letters become `�`.
Future<String> _start(File f) async {
  final open = await f.open();
  try {
    return utf8.decode(await open.read(64 * 1024), allowMalformed: true);
  } finally {
    await open.close();
  }
}

/// The songs that stopped or needed another try, as the engine noted them
/// (`trouble.rs`): one `<ms> <what happened>` line each. Null when there are none.
Future<CrashEntry?> playbackProblems(File file) async {
  final List<String> lines;
  try {
    lines = const LineSplitter().convert(await _start(file));
  } on FileSystemException {
    return null;
  }
  final found = <(int, String)>[];
  for (final l in lines) {
    final space = l.indexOf(' ');
    final ms = space < 0 ? null : int.tryParse(l.substring(0, space));
    if (ms != null) found.add((ms, l.substring(space + 1)));
  }
  if (found.isEmpty) return null;
  return CrashEntry(
    kind: 'Playback problems',
    timeMs: found.last.$1,
    text: [
      for (final (ms, what) in found.reversed)
        '${DateTime.fromMillisecondsSinceEpoch(ms, isUtc: true).toIso8601String()} $what',
    ].join('\n'),
    expected: true, // The app stayed open.
  );
}

/// The text the listener copies. Web addresses keep only their site (stream
/// links carry signatures), and long traces are cut, so it is safe to paste
/// into a chat.
String crashReport({
  required List<CrashEntry> entries,
  required String appVersion,
  required String os,
  required DateTime now,
  int maxBytes = 48 * 1024,
}) {
  final b = StringBuffer()
    ..writeln('$appName crash report')
    ..writeln('app $appVersion · $os · made ${now.toUtc().toIso8601String()}')
    ..writeln();
  if (entries.isEmpty) b.writeln('No crashes recorded.');
  for (final e in entries) {
    b
      ..writeln(
        '== ${e.kind} · ${DateTime.fromMillisecondsSinceEpoch(e.timeMs).toUtc().toIso8601String()}',
      )
      ..writeln(redact(e.text).trim())
      ..writeln();
  }
  final s = b.toString();
  return s.length > maxBytes ? '${s.substring(0, maxBytes)}\n[cut]' : s;
}

final _url = RegExp(r'''(https?|wss?)://([^/\s?#"']+)[^\s"']*''');

/// `https://rr3.googlevideo.com/videoplayback?sig=…` → `https://rr3.googlevideo.com/…`
String redact(String s) => s.replaceAllMapped(
  _url,
  (m) =>
      '${m[1]}://${m[2]}${m[0]!.length > m[1]!.length + 3 + m[2]!.length ? '/…' : ''}',
);
