import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:media_kit/media_kit.dart';

import '../player/leftover_players.dart';

/// Plays the hearing check's beeps, apart from the music: no filters and no queue.
abstract interface class BeepPlayer {
  /// Completes once the sound really plays, and fails if it can't. [onDone] is called
  /// when it has played to its end.
  Future<void> play(Uint8List wav, {required void Function() onDone});
  Future<void> stop();
}

class MediaKitBeepPlayer implements BeepPlayer {
  MediaKitBeepPlayer(
    this._dir, {
    this.create = Player.new,
    this.write = _write,
  });

  final Directory _dir;
  final Player Function() create;
  final Future<void> Function(File file, Uint8List wav) write;

  static Future<void> _write(File file, Uint8List wav) =>
      file.writeAsBytes(wav, flush: true);

  static const _limit = Duration(seconds: 5);

  /// Made for the first beep: most listeners never take the check.
  Player? _player;
  PlayerLease? _lease;
  final _subs = <StreamSubscription<Object?>>[];

  /// Two files take turns, so one is never overwritten while it plays.
  int _turn = 0;

  /// Goes up with every beep and every stop. What was still being prepared then must
  /// not be heard any more.
  int _seq = 0;
  Completer<void>? _starting;

  @override
  Future<void> play(Uint8List wav, {required void Function() onDone}) {
    final started = _replace();
    // All of it: a phone that never answers must not leave the buttons waiting.
    return _play(_seq, started, wav, onDone).timeout(_limit);
  }

  Completer<void> _replace() {
    _seq++;
    final old = _starting;
    if (old != null && !old.isCompleted) {
      old.completeError(const BeepReplaced());
    }
    final next = _starting = Completer<void>();
    // An error can come while the file is still being prepared.
    next.future.ignore();
    return next;
  }

  Future<void> _play(
    int seq,
    Completer<void> started,
    Uint8List wav,
    void Function() onDone,
  ) async {
    void check() {
      if (seq != _seq) throw const BeepReplaced();
    }

    final file = File('${_dir.path}/hearing_beep_${_turn ^= 1}.wav');
    await write(file, wav);
    check();
    await _unsubscribe();
    check();
    var p = _player;
    if (p == null) {
      _player = p = create();
      _lease = LeftoverPlayers.opened(p);
    }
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
    _replace();
    final p = _player;
    final lease = _lease;
    _lease = null;
    _player = null;
    await _unsubscribe();
    if (p == null || !await lease!.take()) return;
    await p.dispose().timeout(_limit);
  }

  Future<void> _unsubscribe() async {
    final old = [..._subs];
    _subs.clear();
    for (final s in old) {
      await s.cancel();
    }
  }
}

/// A newer beep or a stop came before this one could be heard.
class BeepReplaced implements Exception {
  const BeepReplaced();
}
