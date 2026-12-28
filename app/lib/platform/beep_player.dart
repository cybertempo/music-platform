import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:media_kit/media_kit.dart';

/// Plays the hearing check's beeps, apart from the music: no filters and no queue.
abstract interface class BeepPlayer {
  /// Completes once the sound really plays, and fails if it can't. [onDone] is called
  /// when it has played to its end.
  Future<void> play(Uint8List wav, {required void Function() onDone});
  Future<void> stop();
}

class MediaKitBeepPlayer implements BeepPlayer {
  MediaKitBeepPlayer(this._dir);

  final Directory _dir;
  static const _limit = Duration(seconds: 5);

  /// Made for the first beep: most listeners never take the check.
  Player? _player;
  final _subs = <StreamSubscription<Object?>>[];

  /// Two files take turns, so one is never overwritten while it plays.
  int _turn = 0;

  @override
  Future<void> play(Uint8List wav, {required void Function() onDone}) =>
      // All of it: a phone that never answers must not leave the buttons waiting.
      _play(wav, onDone).timeout(_limit);

  Future<void> _play(Uint8List wav, void Function() onDone) async {
    final file = File('${_dir.path}/hearing_beep_${_turn ^= 1}.wav');
    await file.writeAsBytes(wav, flush: true);
    final p = _player ??= Player();
    await _unsubscribe();
    final started = Completer<void>();
    // An error can come while the file is still being opened.
    started.future.ignore();
    _subs
      ..add(
        p.stream.error.listen((e) {
          if (!started.isCompleted) started.completeError(StateError(e));
        }),
      )
      ..add(
        // Time only moves on once the phone takes the sound.
        p.stream.position.listen((at) {
          if (at > Duration.zero && !started.isCompleted) started.complete();
        }),
      )
      ..add(
        p.stream.completed.listen((end) {
          if (!end) return;
          if (!started.isCompleted) started.complete();
          onDone();
        }),
      );
    await p.open(Media(file.uri.toString()));
    await started.future;
  }

  @override
  Future<void> stop() async {
    await _unsubscribe();
    final p = _player;
    _player = null;
    await p?.dispose().timeout(_limit);
  }

  Future<void> _unsubscribe() async {
    final old = [..._subs];
    _subs.clear();
    for (final s in old) {
      await s.cancel();
    }
  }
}
