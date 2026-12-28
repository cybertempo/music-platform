import 'dart:async';

import 'package:app_api/app_api.dart';
import 'package:audio_session/audio_session.dart';

/// What the system tells a music app about other sounds and outputs.
abstract interface class FocusEvents {
  /// Headphones unplugged or a Bluetooth headset disconnected.
  Stream<void> get becomingNoisy;

  /// A call, navigation prompt or another app's audio starting or ending.
  Stream<AudioInterruptionEvent> get interruptions;

  /// Asks for (or gives up) audio focus.
  Future<bool> setActive(bool on);
}

class SystemFocusEvents implements FocusEvents {
  SystemFocusEvents(this._session);
  final AudioSession _session;

  static Future<SystemFocusEvents> open() async {
    final s = await AudioSession.instance;
    await s.configure(const AudioSessionConfiguration.music());
    return SystemFocusEvents(s);
  }

  @override
  Stream<void> get becomingNoisy => _session.becomingNoisyEventStream;
  @override
  Stream<AudioInterruptionEvent> get interruptions =>
      _session.interruptionEventStream;
  @override
  Future<bool> setActive(bool on) => _session.setActive(on);
}

/// Plays nicely with the rest of the phone, as every music app must:
/// - unplugging headphones pauses, instead of blasting the speaker;
/// - a call or another player pauses, and playback resumes afterwards only if it
///   was a short interruption and it was playing before;
/// - a navigation prompt lowers the volume briefly instead of pausing;
/// - audio focus is requested whenever playback starts, so other players pause.
class AudioFocus {
  AudioFocus(
    this._events,
    this._playback,
    this._commands, {
    this.sleepTimersEnded,
  }) {
    _subs
      ..add(_events.becomingNoisy.listen((_) => _pause()))
      ..add(_events.interruptions.listen(_onInterruption))
      ..add(_playback.changes.listen(_onPlayback));
    _onPlayback(_playback.current);
  }

  final FocusEvents _events;
  final Read<Playback> _playback;
  final Commands _commands;

  /// How many sleep timers have run out. One that does during a call must keep the
  /// music from coming back after it.
  final int Function()? sleepTimersEnded;
  int? _endedBefore;
  final _subs = <StreamSubscription<Object?>>[];
  var _n = 0;

  /// Paused by an interruption (not by the listener), so it may resume after.
  bool _pausedByInterruption = false;

  /// Volume before ducking, restored when the interruption ends.
  int? _duckedFrom;
  bool _active = false;

  /// The ducked volume, as a share of the listener's volume.
  static const duckShare = 0.3;

  String get _id => 'focus-${_n++}';

  bool get _playing => switch (_playback.current.status) {
    Status.playing || Status.loading || Status.buffering => true,
    _ => false,
  };

  void _onPlayback(Playback p) {
    final playing = _playing;
    if (playing && !_active) {
      _active = true;
      unawaited(_events.setActive(true));
    }
    if (playing) _pausedByInterruption = false;
  }

  Future<void> _pause() async {
    if (_playing) await _commands.pause(commandId: _id);
  }

  Future<void> _onInterruption(AudioInterruptionEvent e) async {
    if (e.begin) {
      switch (e.type) {
        case AudioInterruptionType.duck:
          if (_playing && _duckedFrom == null) {
            final v = _playback.current.volume;
            _duckedFrom = v;
            await _commands.setVolume(
              commandId: _id,
              volume: (v * duckShare).round(),
            );
          }
        case AudioInterruptionType.pause:
          if (_playing) {
            _endedBefore = sleepTimersEnded?.call();
            await _commands.pause(commandId: _id);
            _pausedByInterruption = true;
          }
        case AudioInterruptionType.unknown:
          // Another player took over for good: pause, and don't come back.
          _active = false;
          await _pause();
      }
    } else {
      final v = _duckedFrom;
      if (v != null) {
        _duckedFrom = null;
        await _commands.setVolume(commandId: _id, volume: v);
      }
      if (e.type == AudioInterruptionType.pause && _pausedByInterruption) {
        _pausedByInterruption = false;
        if (sleepTimersEnded?.call() == _endedBefore) {
          await _commands.resume(commandId: _id);
        }
      }
    }
  }

  Future<void> dispose() async {
    for (final s in _subs) {
      await s.cancel();
    }
  }
}
