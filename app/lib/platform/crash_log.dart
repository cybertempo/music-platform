import 'dart:io';

import 'package:app_api/brand.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

/// Keeps what the app needs for a crash report, on the device only:
/// Dart errors (written here), Rust panics (written by the engine), Java crashes
/// and Android's own record of why the app last closed (from the host).
/// Nothing is sent anywhere. The listener copies the report and pastes it
/// themselves.
class CrashLog {
  CrashLog(this.dir);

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

  /// Everything recorded, newest first.
  Future<List<CrashEntry>> entries() async {
    final out = <CrashEntry>[];
    for (final (name, kind) in const [
      ('dart-last.txt', 'App error'),
      ('rust-last.txt', 'Engine error'),
      ('jvm-last.txt', 'Android error'),
    ]) {
      final f = File('${dir.path}/$name');
      if (!f.existsSync()) continue;
      final e = CrashEntry.parse(kind, f.readAsStringSync());
      if (e != null) out.add(e);
    }
    if (Platform.isAndroid) {
      try {
        final exits =
            await _channel.invokeListMethod<Map<Object?, Object?>>(
              'recentExits',
            ) ??
            const [];
        for (final x in exits) {
          out.add(
            CrashEntry(
              kind: switch (x['kind']) {
                'native' => 'Closed unexpectedly (native crash)',
                'not_responding' => 'Stopped responding',
                _ => 'Closed unexpectedly',
              },
              timeMs: (x['timeMs'] as num?)?.toInt() ?? 0,
              text: [
                ?x['description'] as String?,
                ?x['trace'] as String?,
              ].join('\n'),
            ),
          );
        }
      } on Object {
        // Older Android, or the host isn't there: only the files above.
      }
    }
    out.sort((a, b) => b.timeMs.compareTo(a.timeMs));
    return out;
  }

  /// Forget everything recorded (after the listener has shared it).
  void clear() {
    for (final n in const ['dart-last.txt', 'rust-last.txt', 'jvm-last.txt']) {
      try {
        File('${dir.path}/$n').deleteSync();
      } on Object {
        // Already gone.
      }
    }
  }
}

@immutable
class CrashEntry {
  const CrashEntry({
    required this.kind,
    required this.timeMs,
    required this.text,
  });
  final String kind;
  final int timeMs;
  final String text;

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
