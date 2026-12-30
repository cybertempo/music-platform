import 'dart:async';

import 'package:app_api/app_api.dart';
import 'package:audio_session/audio_session.dart';

import '../player/master_volume.dart';

/// What the system tells a music app about other sounds and outputs.
abstract interface class FocusEvents {
  /// Headphones unplugged or a Bluetooth headset disconnected.
  Stream<void> get becomingNoisy;

  /// A call, navigation prompt or another app's audio starting or ending.
  Stream<AudioInterruptionEvent> get interruptions;

  /// Asks for (or gives up) audio focus. False if refused, as during a call.
  ///
  /// Android lowers music by itself for a short sound and doesn't say so. For a [test]
  /// that would spoil the answers, so then it leaves the sound alone and tells the app.
  Future<bool> setActive(bool on, {bool test = false});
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
  Future<bool> setActive(bool on, {bool test = false}) =>
      _session.setActive(on, androidWillPauseWhenDucked: test);
}

/// Plays nicely with the rest of the phone, as every music app must:
/// - unplugging headphones pauses, instead of blasting the speaker;
/// - a call or another player pauses, and playback resumes afterwards only if it
///   was a short interruption and it was playing before;
/// - a navigation prompt lowers the volume briefly instead of pausing;
/// - audio focus is requested whenever playback starts, so other players pause.
///
/// During a headphone test (the listening test or the hearing check) any other sound
/// stops everything, and only the listener starts it again: an answer about a sound that
/// was lowered or covered would be wrong.
class AudioFocus {
  /// [listenerPauses] fires when the listener pauses, also when the music is silent
  /// already.
  AudioFocus(
    this._events,
    this._playback,
    this._commands,
    this._volume, {
    Stream<void> listenerPauses = const Stream.empty(),
    this.onTest,
  }) {
    _subs
      ..add(_events.becomingNoisy.listen((_) => _stopForGood()))
      ..add(listenerPauses.listen((_) => _pausesBefore = 0))
      ..add(_events.interruptions.listen(_onInterruption))
      ..add(_playback.changes.listen(_onPlayback));
    _onPlayback(_playback.current);
  }

  final FocusEvents _events;
  final Read<Playback> _playback;
  final Commands _commands;
  final MasterVolume _volume;
  final _subs = <StreamSubscription<Object?>>[];
  var _n = 0;

  /// Told when a headphone test was interrupted, and when it goes on.
  final void Function({required bool interrupted})? onTest;
  bool _testing = false;
  bool _interrupted = false;

  /// How often a test was stopped: one that comes while focus is asked for counts.
  int _stops = 0;

  /// The interruptions that must end before the music goes on. Above 0 only while an
  /// interruption, and nothing else since, keeps it silent.
  int _pausesBefore = 0;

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
      unawaited(_events.setActive(true, test: _testing));
    }
    // Only when it starts: the news that it still plays may be from before the pause.
    if (playing && !_wasPlaying) {
      _pausesBefore = 0;
      unawaited(_duck(1)); // The end of a prompt from before may never be told.
    }
    final starts = playing && !_wasPlaying;
    _wasPlaying = playing;
    if (starts && _interrupted) unawaited(_goOn());
  }

  /// The listener started the music again, in the middle of a listening test.
  Future<void> _goOn() async {
    if (!await beginTest()) await _pauseForGood();
  }

  /// A headphone test starts, or goes on after an interruption. False if the phone
  /// doesn't allow sound now, as during a call.
  Future<bool> beginTest() async {
    final stops = _stops;
    _testing = true;
    _pausesBefore = 0;
    await _duck(1);
    // Given up first: the session answers "yes" without asking while it has a request.
    await _events.setActive(false);
    final ok = _active = await _events.setActive(true, test: true);
    if (!ok) await _events.setActive(false);
    if (ok && stops == _stops) _setInterrupted(false);
    return ok;
  }

  /// The test is over, however it ended.
  Future<void> endTest() async {
    if (!_testing) return;
    _testing = false;
    _setInterrupted(false);
    await _events.setActive(false);
    _active = _playing;
    if (_active) await _events.setActive(true);
  }

  void _setInterrupted(bool on) {
    if (_interrupted == on) return;
    _interrupted = on;
    onTest?.call(interrupted: on);
  }

  /// Unplugged, or another sound during a test.
  Future<void> _stopForGood() async {
    if (_testing) {
      _stops++;
      _setInterrupted(true);
    }
    await _pauseForGood();
  }

  /// The music doesn't come back by itself, whatever interrupted it before.
  Future<void> _pauseForGood() async {
    _pausesBefore = 0;
    if (_playing) await _commands.pause(commandId: _id);
  }

  Future<void> _onInterruption(AudioInterruptionEvent e) async {
    if (_testing) {
      if (!e.begin) return;
      if (e.type == AudioInterruptionType.unknown) _active = false;
      return _stopForGood();
    }
    if (e.begin) {
      switch (e.type) {
        case AudioInterruptionType.duck:
          if (_playing) await _duck(duckShare);
        case AudioInterruptionType.pause:
          if (_pausesBefore > 0) {
            _pausesBefore++;
          } else if (_playing) {
            _pausesBefore = 1;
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
          --_pausesBefore == 0;
      await _duck(1);
      if (goOn) await _commands.resume(commandId: _id);
    }
  }

  Future<void> _duck(double share) async {
    try {
      await _volume.setShare(Quieter.prompt, share);
    } on Object {
      // The player sets it again before it plays anything.
    }
  }

  Future<void> dispose() async {
    for (final s in _subs) {
      await s.cancel();
    }
  }
}
