import 'dart:async';
import 'dart:math';

import 'package:app_api/app_api.dart';
import 'package:flutter/services.dart';

/// Where the system sends the music.
typedef OutputDevice = ({String id, String name, String kind});

abstract interface class OutputEvents {
  Future<OutputDevice?> current();

  /// After a device connects or disconnects.
  Stream<OutputDevice> get changes;

  /// How far the phone's music volume is below full, in dB. Null if unknown.
  Future<double?> volumeDb();
}

/// The Android side (OutputChannel.kt).
class SystemOutputEvents implements OutputEvents {
  SystemOutputEvents() {
    channel.setMethodCallHandler((call) async {
      final d = parse(call.arguments);
      if (call.method == 'changed' && d != null) _changes.add(d);
    });
  }

  static const channel = MethodChannel('dev.cybertempo.music_app/output');
  final _changes = StreamController<OutputDevice>.broadcast();

  @override
  Stream<OutputDevice> get changes => _changes.stream;
  @override
  Future<OutputDevice?> current() async =>
      parse(await channel.invokeMethod<Object?>('current'));

  @override
  Future<double?> volumeDb() => channel.invokeMethod<double>('volumeDb');

  static OutputDevice? parse(Object? v) => switch (v) {
    {
      'id': final String id,
      'name': final String name,
      'kind': final String kind,
    } =>
      (id: id, name: name, kind: kind),
    _ => null,
  };
}

/// Reports the output at start, after every change, and when playback starts: the
/// listener can also move the music between two connected devices, which the system
/// doesn't announce.
class OutputWatcher {
  OutputWatcher(this._events, Read<Playback> playback, this._report) {
    _subs
      ..add(_events.changes.listen(_set))
      ..add(
        playback.changes.listen((p) {
          final playing = p.status == Status.playing;
          if (playing && !_playing) unawaited(refresh());
          _playing = playing;
        }),
      );
  }

  final OutputEvents _events;
  final void Function(OutputDevice) _report;
  final _subs = <StreamSubscription<Object?>>[];
  bool _playing = false;
  OutputDevice? _last;

  Future<void> refresh() async {
    final OutputDevice? d;
    try {
      d = await _events.current();
    } on PlatformException {
      return; // Keep the last known one.
    }
    if (d != null) _set(d);
  }

  void _set(OutputDevice d) {
    if (d == _last) return;
    _last = d;
    _report(d);
  }

  Future<void> dispose() async {
    for (final s in _subs) {
      await s.cancel();
    }
  }
}

/// Reports how loud the phone is set while music plays, for the loudness warnings.
/// `volumeDb` is null when it stops.
class LoudnessWatcher {
  LoudnessWatcher(
    this._events,
    Read<Playback> playback,
    this._report, {
    this.every = const Duration(seconds: 10),
  }) {
    _sub = playback.changes.listen(_onPlayback);
  }

  final OutputEvents _events;
  final void Function(double secs, double? volumeDb) _report;
  final Duration every;
  late final StreamSubscription<Object?> _sub;
  Timer? _timer;
  int _volume = 100;

  void _onPlayback(Playback p) {
    _volume = p.volume;
    final playing = p.status == Status.playing;
    if (playing == (_timer != null)) return;
    _timer?.cancel();
    _timer = playing
        ? Timer.periodic(every, (_) => unawaited(_sample()))
        : null;
    if (!playing) _report(0, null);
  }

  Future<void> _sample() async {
    final double? phone;
    try {
      phone = await _events.volumeDb();
    } on PlatformException {
      return; // Try again at the next one.
    }
    if (_timer == null) return;
    // The player's own volume is a cubic curve (mpv's).
    final app = _volume > 0 ? 60 * log(_volume / 100) / ln10 : null;
    _report(
      every.inMilliseconds / 1000,
      phone == null || app == null ? null : phone + app,
    );
  }

  Future<void> dispose() {
    _timer?.cancel();
    return _sub.cancel();
  }
}
