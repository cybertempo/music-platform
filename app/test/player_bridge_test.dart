import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/player/player_backend.dart';
import 'package:music_app/player/player_bridge.dart';
import 'package:music_app/src/rust/api/dto.dart';
import 'package:music_app/src/rust/frb_generated.dart';

class FakeEngine implements RustLibApi {
  final commands = StreamController<PlayerCommandDto>.broadcast();
  final heard = <PlayerEventDto>[];
  @override
  Stream<PlayerCommandDto> crateApiEnginePlayerCommands() => commands.stream;
  @override
  Future<void> crateApiEngineReportPlayerEvent({
    required PlayerEventDto event,
  }) async => heard.add(event);
  @override
  dynamic noSuchMethod(Invocation i) => super.noSuchMethod(i);
}

class FakePlayer implements PlayerBackend {
  final events$ = StreamController<BackendEvent>.broadcast();
  final opens = <Completer<void>>[];
  @override
  BackendStateChanged state = const BackendStateChanged(
    playing: true,
    buffering: false,
    completed: false,
  );
  @override
  Stream<BackendEvent> get events => events$.stream;
  @override
  Future<void> open(
    String url, {
    Map<String, String> headers = const {},
    Duration start = Duration.zero,
    bool autoplay = true,
  }) {
    opens.add(Completer());
    return opens.last.future;
  }

  @override
  Future<void> stop() async {}
  @override
  dynamic noSuchMethod(Invocation i) => super.noSuchMethod(i);
}

void main() {
  final engine = FakeEngine();
  RustLib.initMock(api: engine);
  late FakePlayer player;
  late PlayerBridge bridge;
  final a = BigInt.one, b = BigInt.two;

  setUp(() async {
    engine.heard.clear();
    player = FakePlayer();
    bridge = PlayerBridge(player);
    await bridge.start();
  });
  tearDown(() async {
    // The real one ends with the app.
    await Future<void>.delayed(Duration.zero);
  });

  Future<void> send(PlayerCommandDto c) async {
    engine.commands.add(c);
    await pumpEventQueue();
  }

  Future<void> load(BigInt entry) => send(
    PlayerCommandDto.load(
      entryId: entry,
      source: const MediaSourceDto(url: 'https://example.invalid/x', headers: []),
      startMs: BigInt.zero,
      autoplay: true,
    ),
  );
  Future<void> says(BackendEvent e) async {
    player.events$.add(e);
    await pumpEventQueue();
  }

  const over = BackendStateChanged(
    playing: false,
    buffering: false,
    completed: true,
  );
  const at200 = BackendPosition(Duration(seconds: 200));

  test('what the last song still says is not said of the next', () async {
    await load(a);
    player.opens[0].complete();
    await pumpEventQueue();
    await says(at200);
    engine.heard.clear();

    await load(b);
    await says(at200);
    await says(over);
    await says(const BackendError('403', forbidden: true));
    expect(engine.heard, isEmpty);

    player.opens[1].complete();
    await pumpEventQueue();
    expect(engine.heard, [
      PlayerEventDto.state(entryId: b, state: PlaybackStateDto.playing),
    ]);
    engine.heard.clear();
    await says(const BackendPosition(Duration(milliseconds: 200)));
    await says(over);
    await says(over);
    expect(engine.heard, hasLength(2));
    expect(engine.heard.first, isA<PlayerEventDto_Position>());
    expect(engine.heard.last, PlayerEventDto.ended(entryId: b));
  });

  test('only the newest of several quick loads speaks', () async {
    await load(a);
    await load(b);
    player.opens[0].complete();
    await pumpEventQueue();
    await says(over);
    expect(engine.heard, isEmpty);
    player.opens[1].complete();
    await pumpEventQueue();
    expect(engine.heard, [
      PlayerEventDto.state(entryId: b, state: PlaybackStateDto.playing),
    ]);

    // Stopped before it was open.
    engine.heard.clear();
    await load(a);
    await send(const PlayerCommandDto.stop());
    player.opens[2].complete();
    await pumpEventQueue();
    await says(over);
    expect(engine.heard, isEmpty);
  });

  test('a song that fails to open is reported, and the same one again plays', () async {
    await load(a);
    player.opens[0].completeError('no such file');
    await pumpEventQueue();
    expect(engine.heard.single, isA<PlayerEventDto_Error>());
    await load(a);
    player.opens[1].complete();
    await pumpEventQueue();
    await says(over);
    expect(engine.heard.last, PlayerEventDto.ended(entryId: a));
  });

  test('the network is looked at before the engine hears of an error', () async {
    var looked = 0;
    player = FakePlayer();
    bridge = PlayerBridge(
      player,
      onError: () async {
        looked++;
        expect(engine.heard.whereType<PlayerEventDto_Error>(), isEmpty);
      },
    );
    await bridge.start();
    await load(a);
    player.opens[0].complete();
    await pumpEventQueue();
    player.events$.add(const BackendError('odd', unreadable: true));
    await pumpEventQueue();
    expect(looked, 1);
    final e = engine.heard.whereType<PlayerEventDto_Error>().last;
    expect(e.kind, PlayerErrorKindDto.decode);
    expect(e.message, 'odd');
  });
}
