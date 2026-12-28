import 'dart:async';

import 'package:app_api/app_api.dart';

import 'engine_port.dart';

/// The sleep timer as the screens see it. The engine runs the timer, so it ends on
/// time with the phone locked; this only counts down for show.
class SleepTimers {
  SleepTimers(this._port, this._now, this._changed);

  final EnginePort _port;
  final int Function() _now;
  final void Function() _changed;

  static const SleepTimer off = (
    mode: TimerMode.off,
    value: null,
    fadeOut: false,
  );

  SleepTimer timer = off;
  int? _endsAt;
  int? _songsLeft;
  int _ended = 0;
  Timer? _tick;

  /// Milliseconds for a timer in minutes, songs for one in songs.
  int? get remaining {
    final end = _endsAt;
    if (end != null) return (end - _now()).clamp(0, 1 << 40);
    return timer.mode == TimerMode.afterTracks ? _songsLeft : null;
  }

  /// How many timers have run out, counting one whose time has passed while the
  /// phone was too deeply asleep for the engine to notice yet.
  int get ended => _ended + (_endsAt != null && remaining == 0 ? 1 : 0);

  void show(SleepViewDto v) {
    timer = switch (v.timer) {
      null => off,
      SleepTimerDto(:final after, :final fadeOut) => switch (after) {
        SleepAfterDto_Minutes(:final field0) => (
          mode: TimerMode.minutes,
          value: field0,
          fadeOut: fadeOut,
        ),
        SleepAfterDto_EndOfSong() => (
          mode: TimerMode.endOfTrack,
          value: null,
          fadeOut: fadeOut,
        ),
        SleepAfterDto_Songs(:final field0) => (
          mode: TimerMode.afterTracks,
          value: field0,
          fadeOut: fadeOut,
        ),
      },
    };
    _endsAt = v.endsAtUnixMs?.toInt();
    _songsLeft = v.songsLeft;
    _ended = v.ended;
    _tick?.cancel();
    _tick = _endsAt == null
        ? null
        : Timer.periodic(const Duration(seconds: 1), (_) => _changed());
    _changed();
  }

  /// Throws [FormatException] for a timer that makes no sense.
  void set(SleepTimer t) {
    int value(int max) => switch (t.value) {
      final v? when v >= 1 && v <= max => v,
      _ => throw FormatException('needs a number from 1 to $max'),
    };
    final after = switch (t.mode) {
      TimerMode.off => null,
      TimerMode.minutes => SleepAfterDto.minutes(value(24 * 60)),
      TimerMode.endOfTrack => const SleepAfterDto.endOfSong(),
      TimerMode.afterTracks => SleepAfterDto.songs(value(999)),
    };
    _port.setSleepTimer(
      after == null ? null : SleepTimerDto(after: after, fadeOut: t.fadeOut),
    );
  }

  void dispose() => _tick?.cancel();
}
