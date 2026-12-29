import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/player/master_volume.dart';
import 'package:music_app/player/player_backend.dart';

/// Notes what it is asked for, in order. As loud as can be until told otherwise.
class LoudPlayer implements PlayerBackend {
  final log = <String>[];
  double volume = 1;
  Completer<void>? slow;
  bool broken = false;

  /// Every level it was set to, when that began.
  final asked = <double>[];

  @override
  Future<void> setVolume(double v) async {
    asked.add(v);
    await slow?.future;
    if (broken) throw StateError('no');
    volume = v;
  }

  @override
  Future<void> open(
    String url, {
    Map<String, String> headers = const {},
    Duration start = Duration.zero,
    bool autoplay = true,
  }) async => log.add('open $volume');
  @override
  Future<void> play() async => log.add('play $volume');
  @override
  Future<void> pause() async => log.add('pause');
  @override
  Future<void> stop() async => log.add('stop');
  @override
  Future<void> seek(Duration position) async => log.add('seek');
  @override
  Future<void> setFilters(String af) async => log.add('filters $volume');
  @override
  Future<void> filterCommand(String label, String param, String v) async {}
  @override
  Future<void> dispose() async {}
  @override
  Stream<BackendEvent> get events => const Stream.empty();
  @override
  BackendStateChanged get state => const BackendStateChanged(
    playing: false,
    buffering: false,
    completed: false,
  );
}

void main() {
  late MasterVolume volume;
  late LoudPlayer player;
  late LimitedBackend limited;
  setUp(() {
    volume = MasterVolume();
    player = LoudPlayer();
    limited = LimitedBackend(player, volume);
  });

  test('every load, retry and Play has the chosen volume first', () async {
    await volume.choose(3);
    await limited.open('a');
    await limited.open('a', start: const Duration(seconds: 9)); // A retry.
    await limited.setFilters('eq'); // Another output or tuning.
    await limited.play();
    expect(player.log, ['open 0.03', 'open 0.03', 'filters 0.03', 'play 0.03']);
  });

  test('nothing plays while the volume cannot be set', () async {
    player.broken = true;
    await expectLater(volume.choose(5), throwsStateError);
    await expectLater(limited.open('a'), throwsStateError);
    await expectLater(limited.play(), throwsStateError);
    expect(player.log, isEmpty);
    player.broken = false;
    await limited.play();
    expect(player.log, ['play 0.05']);
  });

  test('a pause is not overtaken by a Play waiting for its volume', () async {
    final slow = player.slow = Completer<void>();
    unawaited(volume.choose(5));
    final play = limited.play();
    final pause = limited.pause();
    slow.complete();
    await (play, pause).wait;
    expect(player.log, ['play 0.05', 'pause']);
  });

  test('of many changes the last one stays', () async {
    final slow = player.slow = Completer<void>();
    final all = [
      volume.choose(100),
      volume.choose(0),
      volume.choose(80),
      volume.choose(8),
    ];
    slow.complete();
    await all.wait;
    expect(player.volume, 0.08);
  });

  test('whatever happens by itself only makes it quieter', () async {
    await volume.choose(20);
    for (final wrong in [7.0, double.infinity, 1.0]) {
      await volume.setShare(Quieter.prompt, wrong);
      await limited.setVolume(wrong); // The engine's own command.
      expect(player.volume, 0.2);
    }
    await volume.setShare(Quieter.prompt, 0.5);
    await limited.setVolume(0.5);
    expect(player.volume, closeTo(0.05, 1e-9));
    await volume.setShare(Quieter.hearingCheck, 0);
    await volume.setShare(Quieter.prompt, 1);
    expect(player.volume, 0, reason: 'the check still goes on');
    await volume.setShare(Quieter.hearingCheck, 1);
    await limited.setVolume(1);
    expect(player.volume, 0.2);
    await volume.setShare(Quieter.prompt, double.nan);
    expect(player.volume, 0);
  });

  test(
    'a prompt, a fade and the listener at once never make it louder',
    () async {
      await volume.choose(80);
      // The engine's fade, while a prompt is spoken and the player is slow to answer.
      var limit = 0.8;
      void check() {
        for (final v in player.asked) {
          expect(v, lessThanOrEqualTo(limit + 1e-9));
        }
        player.asked.clear();
      }

      check();
      player.slow = Completer();
      final all = [
        limited.setVolume(0.5),
        volume.setShare(Quieter.prompt, 0.3),
        limited.setVolume(0.4),
      ];
      await pumpEventQueue();
      check();
      // Turned down while the last write is still on its way, then both end.
      all.add(volume.choose(10));
      limit = 0.1;
      all
        ..add(volume.setShare(Quieter.prompt, 1))
        ..add(limited.setVolume(1));
      player.slow!.complete();
      player.slow = null;
      await Future.wait(all);
      check();
      expect(player.volume, closeTo(0.1, 1e-9));
      // And a load that waits for its turn has the newest level.
      await limited.open('b');
      expect(player.log.last, 'open 0.1');
    },
  );
}
