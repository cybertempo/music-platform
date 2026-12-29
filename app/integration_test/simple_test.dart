import 'dart:async';

import 'package:app_api/app_api.dart';

import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:music_app/api/engine_app_api.dart';
import 'package:music_app/api/engine_port.dart' show FrbEnginePort;
import 'package:music_app/main.dart';
import 'package:music_app/player/player_backend.dart';
import 'package:music_app/src/rust/api/dto.dart';
import 'package:music_app/src/rust/api/engine.dart';
import 'package:music_app/src/rust/frb_generated.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  setUpAll(() async {
    await RustLib.init();
    startEngine(config: await engineConfig());
  });

  test('engine starts and is idempotent', () async {
    expect(engineVersion(), isNotEmpty);
    startEngine(config: await engineConfig());
    expect(queueSnapshot().entries, isEmpty);
  });

  test('a new player-command listener replaces the old one', () async {
    var firstDone = false;
    final first = playerCommands().listen(
      (_) {},
      onDone: () => firstDone = true,
    );
    final second = playerCommands().listen((_) {});
    await Future<void>.delayed(const Duration(milliseconds: 100));
    expect(firstDone, isTrue); // old listener closed cleanly, no error
    unawaited(first.cancel());
    unawaited(second.cancel());
  });

  test('engine events stream delivers queue updates', () async {
    final events = <EngineEventDto>[];
    final sub = engineEvents().listen(events.add);
    await Future<void>.delayed(const Duration(milliseconds: 100));
    // Start/idempotence emitted nothing yet; a player state event emits one.
    await reportPlayerEvent(
      load: 0,
      seq: 1,
      event: const PlayerEventDto.state(state: PlaybackStateDto.paused),
    );
    await Future<void>.delayed(const Duration(milliseconds: 200));
    expect(events.whereType<EngineEventDto_PlaybackStateChanged>(), isNotEmpty);
    unawaited(sub.cancel());
  });

  test('player events reach the engine', () async {
    // No entry loaded: a state event is accepted and ignored safely.
    await reportPlayerEvent(
      load: 0,
      seq: 1,
      event: const PlayerEventDto.state(state: PlaybackStateDto.paused),
    );
  });

  test(
    'the real adapter starts, saves UI preferences and rejects bad input',
    () async {
      final api = EngineAppApi(const FrbEnginePort(), player: _SilentBackend())
        ..start();
      expect(api.queue.current.entries, isEmpty);
      await api.commands.setUiPref(commandId: '1', key: 'test.key', value: 'v');
      final again = EngineAppApi(
        const FrbEnginePort(),
        player: _SilentBackend(),
      )..start();
      expect(again.uiPrefs.current['test.key'], 'v');
      await again.commands.removeUiPref(commandId: '2', key: 'test.key');
      final r = await api.commands.play(
        commandId: '3',
        trackId: 'not a track id',
      );
      expect(r, isA<Rejected>());
      await api.dispose();
      await again.dispose();
    },
  );
}

class _SilentBackend implements PlayerBackend {
  @override
  Stream<BackendEvent> get events => const Stream.empty();
  @override
  BackendStateChanged get state => const BackendStateChanged(
    playing: false,
    buffering: false,
    completed: false,
  );
  @override
  Future<void> open(
    String url, {
    Map<String, String> headers = const {},
    Duration start = Duration.zero,
    bool autoplay = true,
  }) async {}
  @override
  Future<void> play() async {}
  @override
  Future<void> pause() async {}
  @override
  Future<void> seek(Duration position) async {}
  @override
  Future<void> stop() async {}
  @override
  Future<void> setVolume(double volume) async {}
  @override
  Future<void> setFilters(String af) async {}
  @override
  Future<void> filterCommand(String label, String param, String value) async {}
  @override
  Future<void> dispose() async {}
}
