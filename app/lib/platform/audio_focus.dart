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
  /// [listenerPauses] fires when the listener pauses, also when the music is silent
  /// already.
  AudioFocus(
    this._events,
    this._playback,
    this._commands, {
    this.sleepTimersEnded,
    Stream<void> listenerPauses = const Stream.empty(),
  }) {
    _subs
      ..add(_events.becomingNoisy.listen((_) => _pauseForGood()))
      ..add(listenerPauses.listen((_) => _pausesBefore = 0))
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

  /// The interruptions that must end before the music goes on. Above 0 only while an
  /// interruption, and nothing else since, keeps it silent.
  int _pausesBefore = 0;

  /// The volume before a prompt lowered it, and what it was lowered to.
  ({int from, int to})? _ducked;
  bool _active = false;
  bool _wasPlaying = false;

  /// The ducked volume, as a share of the listener's volume.
  static const duckShare = 0.3;

  /// The start of every command ID used here, to tell them from the listener's.
  static const idPrefix = 'focus-';

  String get _id => '$idPrefix${_n++}';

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
    // Only when it starts: the news that it still plays may be from before the pause.
    if (playing && !_wasPlaying) _pausesBefore = 0;
    _wasPlaying = playing;
  }

  /// The music doesn't come back by itself, whatever interrupted it before.
  Future<void> _pauseForGood() async {
    _pausesBefore = 0;
    if (_playing) await _commands.pause(commandId: _id);
  }

  Future<void> _onInterruption(AudioInterruptionEvent e) async {
    if (e.begin) {
      switch (e.type) {
        case AudioInterruptionType.duck:
          if (_playing && _ducked == null) {
            final from = _playback.current.volume;
            final to = (from * duckShare).round();
            _ducked = (from: from, to: to);
            await _commands.setVolume(commandId: _id, volume: to);
          }
        case AudioInterruptionType.pause:
          if (_pausesBefore > 0) {
            _pausesBefore++;
          } else if (_playing) {
            _pausesBefore = 1;
            _endedBefore = sleepTimersEnded?.call();
            await _commands.pause(commandId: _id);
          }
        case AudioInterruptionType.unknown:
          // Another player took over for good: pause, and don't come back.
          _active = false;
          await _pauseForGood();
      }
    } else {
      final goOn =
          e.type == AudioInterruptionType.pause &&
          _pausesBefore > 0 &&
          --_pausesBefore == 0 &&
          sleepTimersEnded?.call() == _endedBefore;
      final ducked = _ducked;
      _ducked = null;
      // A volume the listener set meanwhile stays.
      if (ducked != null && _playback.current.volume == ducked.to) {
        await _commands.setVolume(commandId: _id, volume: ducked.from);
      }
      if (goOn) await _commands.resume(commandId: _id);
    }
  }

  Future<void> dispose() async {
    for (final s in _subs) {
      await s.cancel();
    }
  }
}
