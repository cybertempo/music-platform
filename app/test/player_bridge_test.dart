import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/player/player_backend.dart';
import 'package:music_app/player/player_bridge.dart';
import 'package:music_app/src/rust/api/dto.dart';
import 'package:music_app/src/rust/frb_generated.dart';

class FakeEngine implements RustLibApi {
  final commands = StreamController<PlayerCommandDto>.broadcast();
  final heard = <PlayerEventDto>[];
  final numbers = <(int, int)>[];
  @override
  Stream<PlayerCommandDto> crateApiEnginePlayerCommands() => commands.stream;
  @override
  Future<void> crateApiEngineReportPlayerEvent({
    required int load,
    required int seq,
    required PlayerEventDto event,
  }) async {
    heard.add(event);
    numbers.add((load, seq));
  }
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
  var loads = 0;

  setUp(() async {
    engine.heard.clear();
    engine.numbers.clear();
    loads = 0;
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
      load: ++loads,
      entryId: entry,
      source: const MediaSourceDto(url: 'https://example.invalid/x', headers: []),
      startMs: BigInt.zero,
      autoplay: true,
    ),
  );

  /// An error is told only after the real network cards were read, which can take
  /// longer than the event queue on a busy computer.
  Future<void> untilError() async {
    while (!engine.heard.any((e) => e is PlayerEventDto_Error)) {
      await Future<void>.delayed(const Duration(milliseconds: 1));
    }
  }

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

  test('every report says which load it is about, and which is newer', () async {
    await says(const BackendStateChanged(playing: false, buffering: false, completed: false));
    await load(a);
    player.opens[0].complete();
    await pumpEventQueue();
    await says(at200);
    await load(a); // The same song from the start.
    player.opens[1].complete();
    await pumpEventQueue();
    await says(over);
    await send(const PlayerCommandDto.stop());
    await says(const BackendStateChanged(playing: false, buffering: false, completed: false));
    expect([for (final (l, _) in engine.numbers) l], [0, 1, 1, 2, 2, 0]);
    expect([for (final (_, s) in engine.numbers) s], [1, 2, 3, 4, 5, 6]);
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
    await untilError();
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

  test('an error from a same-entry reload keeps its original load', () async {
    await load(a);
    player.opens[0].complete();
    await pumpEventQueue();

    // Put both deliveries ahead of the asynchronous connection lookup.
    player.events$.add(const BackendError('old stream failed', network: true));
    engine.commands.add(
      PlayerCommandDto.load(
        load: ++loads,
        entryId: a,
        source: const MediaSourceDto(
          url: 'https://example.invalid/retry',
          headers: [],
        ),
        startMs: BigInt.zero,
        autoplay: true,
      ),
    );
    scheduleMicrotask(
      () => scheduleMicrotask(() => player.opens[1].complete()),
    );
    await untilError();
    final index = engine.heard.indexWhere((e) => e is PlayerEventDto_Error);
    expect(index, isNot(-1));
    expect(engine.numbers[index].$1, 1);
  });
}
