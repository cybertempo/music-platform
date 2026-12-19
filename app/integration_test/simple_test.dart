import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:music_app/main.dart';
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
    final first = playerCommands().listen((_) {}, onDone: () => firstDone = true);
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
    await reportPlayerEvent(event: const PlayerEventDto.state(state: PlaybackStateDto.paused));
    await Future<void>.delayed(const Duration(milliseconds: 200));
    expect(events.whereType<EngineEventDto_PlaybackStateChanged>(), isNotEmpty);
    unawaited(sub.cancel());
  });

  test('player events reach the engine', () async {
    // No entry loaded: a state event is accepted and ignored safely.
    await reportPlayerEvent(event: const PlayerEventDto.state(state: PlaybackStateDto.paused));
  });
}
