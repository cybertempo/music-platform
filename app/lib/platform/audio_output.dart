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

  static const channel = MethodChannel('dev.cybertempo.xendale/output');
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
      ..add(
        _events.changes.listen((d) {
          _asked++; // What was asked before this is out of date.
          _set(d);
        }),
      )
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

  /// Numbers the questions, so only the answer to the newest one counts.
  int _asked = 0;

  Future<void> refresh() async {
    final asked = ++_asked;
    final OutputDevice? d;
    try {
      d = await _events.current();
    } on PlatformException {
      return; // Keep the last known one.
    }
    if (d != null && asked == _asked) _set(d);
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

/// Reports how loud the phone is set while music plays, for the loudness warnings: how
/// long at which volume, every [every] and also when the music stops, the volume in the
/// app changes or the sound moves to another device. `volumeDb` is null when it stops.
class LoudnessWatcher {
  LoudnessWatcher(
    this._events,
    Read<Playback> playback,
    this._report, {
    this.every = const Duration(seconds: 10),
  }) {
    _subs
      ..add(playback.changes.listen(_onPlayback))
      ..add(_events.changes.listen(_onOutput));
  }

  final OutputEvents _events;
  final void Function(double secs, double? volumeDb) _report;
  final Duration every;
  final _subs = <StreamSubscription<Object?>>[];
  Timer? _timer;
  int _volume = 100;

  /// How long music has played since the last report.
  final _since = Stopwatch();

  /// The phone's volume when it was last asked, and whether that worked.
  double? _phone;
  bool _known = false;

  /// Numbers the questions about it. An answer that comes after a newer question, or
  /// after the sound moved to another device, is dropped.
  int _asked = 0;

  void _onPlayback(Playback p) {
    final playing = p.status == Status.playing;
    if (_timer != null && (!playing || p.volume != _volume)) _account();
    _volume = p.volume;
    if (playing == (_timer != null)) return;
    if (playing) {
      _since.start();
      _timer = Timer.periodic(every, (_) => unawaited(_sample()));
      unawaited(_ask());
    } else {
      _timer?.cancel();
      _timer = null;
      _since.stop();
      _report(0, null);
    }
  }

  void _onOutput(OutputDevice _) {
    if (_timer == null) return;
    _account();
    // Each device has its own volume.
    _known = false;
    unawaited(_ask());
  }

  /// False if the system didn't say; then the time counts once it does.
  Future<bool> _ask() async {
    final asked = ++_asked;
    try {
      final db = await _events.volumeDb();
      if (asked != _asked) return false;
      _phone = db;
      return _known = true;
    } on PlatformException {
      return false; // Try again at the next one.
    }
  }

  Future<void> _sample() async {
    if (await _ask() && _timer != null) _account();
  }

  /// Reports the time since the last report, at the volume it was played with.
  void _account() {
    if (!_known) return;
    final secs = _since.elapsedMicroseconds / Duration.microsecondsPerSecond;
    _since.reset();
    // The player's own volume is a cubic curve (mpv's).
    final app = _volume > 0 ? 60 * log(_volume / 100) / ln10 : null;
    final phone = _phone;
    _report(secs, phone == null || app == null ? null : phone + app);
  }

  Future<void> dispose() async {
    _timer?.cancel();
    _timer = null;
    for (final s in _subs) {
      await s.cancel();
    }
  }
}
