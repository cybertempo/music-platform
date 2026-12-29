import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:media_kit/media_kit.dart';

import '../player/leftover_players.dart';

/// Plays the hearing check's beeps, apart from the music: no filters and no queue.
abstract interface class BeepPlayer {
  Future<void> play(Uint8List wav);
  Future<void> stop();
}

class MediaKitBeepPlayer implements BeepPlayer {
  MediaKitBeepPlayer(this._dir);

  final Directory _dir;

  /// Made for the first beep: most listeners never take the check.
  Player? _player;

  /// Two files take turns, so one is never overwritten while it plays.
  int _turn = 0;

  @override
  Future<void> play(Uint8List wav) async {
    final file = File('${_dir.path}/hearing_beep_${_turn ^= 1}.wav');
    await file.writeAsBytes(wav, flush: true);
    var p = _player;
    if (p == null) {
      _player = p = Player();
      unawaited(LeftoverPlayers.opened(p));
    }
    await p.open(Media(file.uri.toString()));
  }

  @override
  Future<void> stop() async {
    final p = _player;
    _player = null;
    if (p == null) return;
    await LeftoverPlayers.closing(p);
    await p.dispose();
  }
}
