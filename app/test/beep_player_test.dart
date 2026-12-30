import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/platform/beep_player.dart';

void main() {
  test('a beep stopped while it is prepared is never heard', () async {
    final writing = Completer<void>();
    var players = 0;
    final beeps = MediaKitBeepPlayer(
      Directory.systemTemp,
      create: () {
        players++;
        throw StateError('no player may be made');
      },
      write: (_, _) => writing.future,
    );
    final play = beeps.play(Uint8List(4), onDone: () => fail('not played'));
    final replaced = expectLater(play, throwsA(isA<BeepReplaced>()));
    await beeps.stop();
    writing.complete();
    await replaced;
    expect(players, 0);
  });
}
