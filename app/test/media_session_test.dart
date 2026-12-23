import 'package:app_api/app_api.dart' hide MediaItem;
import 'package:audio_service/audio_service.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/api/unsupported_commands.dart';
import 'package:music_app/api/value.dart';
import 'package:music_app/platform/media_session.dart';

class Cmds extends UnsupportedCommands {
  final calls = <String>[];
  Future<Reply> _ok(String c) async {
    calls.add(c);
    return const Ack();
  }

  @override
  Future<Reply> resume({required String commandId}) => _ok('resume');
  @override
  Future<Reply> pause({required String commandId}) => _ok('pause');
  @override
  Future<Reply> next({required String commandId}) => _ok('next');
  @override
  Future<Reply> previous({required String commandId}) => _ok('previous');
  @override
  Future<Reply> seek({required String commandId, required int ms}) =>
      _ok('seek $ms');
}

class Locks implements PlaybackLocks {
  final held = <bool>[];
  @override
  Future<void> hold(bool on) async => held.add(on);
}

final TrackView song = (
  trackId: 'ytmusic:a',
  title: "God's Plan",
  romanizedTitle: null,
  artists: [(artistId: 'ytmusic:UC', name: 'Drake', romanizedName: null)],
  album: (albumId: null, title: 'Scorpion'),
  artwork: const UrlArt('https://example.invalid/a.jpg'),
  durationMs: 198000,
  sourceLabel: 'YouTube Music',
  versionLabel: '',
  availability: Availability.available,
  reason: null,
  offlineState: null,
  liked: false,
  inListenLater: false,
);

Playback state(Status s, {TrackView? track, int pos = 0}) => (
  status: s,
  entryId: track == null ? null : '1',
  track: track,
  positionMs: pos,
  sampledAt: 5000,
  durationMs: 198000,
  volume: 100,
  outputRouteName: '',
  errorCode: null,
);

void main() {
  late Value<Playback> playback;
  late Cmds cmds;
  late Locks locks;
  late MediaSession session;

  setUp(() {
    playback = Value<Playback>(state(Status.idle));
    cmds = Cmds();
    locks = Locks();
    session = MediaSession(playback, cmds, locks: locks);
  });
  tearDown(() => session.dispose());

  Future<void> settle() => Future<void>.delayed(Duration.zero);

  test('shows the playing song to the system and holds the locks', () async {
    playback.set(state(Status.playing, track: song, pos: 1200));
    await settle();
    final item = session.mediaItem.value!;
    expect(item.title, "God's Plan");
    expect(item.artist, 'Drake');
    expect(item.album, 'Scorpion');
    expect(item.duration, const Duration(seconds: 198));
    expect(item.artUri.toString(), 'https://example.invalid/a.jpg');
    final s = session.playbackState.value;
    expect(s.playing, isTrue);
    expect(s.processingState, AudioProcessingState.ready);
    expect(s.updatePosition, const Duration(milliseconds: 1200));
    expect(s.controls.map((c) => c.action), [
      MediaAction.skipToPrevious,
      MediaAction.pause,
      MediaAction.skipToNext,
    ]);
    expect(locks.held.last, isTrue);
  });

  test('a steady clock is not sent again; a seek is', () async {
    playback.set(state(Status.playing, track: song, pos: 1000));
    await settle();
    var sends = 0;
    final sub = session.playbackState.listen((_) => sends++);
    await settle();
    sends = 0;
    Playback at(int pos, int sampledAt) => (
      status: Status.playing,
      entryId: '1',
      track: song,
      positionMs: pos,
      sampledAt: sampledAt,
      durationMs: 198000,
      volume: 100,
      outputRouteName: '',
      errorCode: null,
    );
    for (var i = 1; i <= 20; i++) {
      playback.set(at(1000 + i * 100, 5000 + i * 100));
    }
    await settle();
    expect(sends, 0);
    playback.set(at(90000, 8000));
    await settle();
    expect(sends, 1);
    expect(
      session.playbackState.value.updatePosition,
      const Duration(seconds: 90),
    );
    await sub.cancel();
  });

  test(
    'pausing releases the locks; loading the next song keeps them',
    () async {
      playback.set(state(Status.loading, track: song));
      await settle();
      expect(session.playbackState.value.playing, isTrue);
      expect(locks.held.last, isTrue);
      playback.set(state(Status.paused, track: song, pos: 4000));
      await settle();
      expect(session.playbackState.value.playing, isFalse);
      expect(session.playbackState.value.controls[1].action, MediaAction.play);
      expect(locks.held.last, isFalse);
    },
  );

  test('system buttons become normal commands', () async {
    await session.play();
    await session.pause();
    await session.skipToNext();
    await session.skipToPrevious();
    await session.seek(const Duration(seconds: 30));
    expect(cmds.calls, ['resume', 'pause', 'next', 'previous', 'seek 30000']);
  });

  test('no song clears the notification', () async {
    playback.set(state(Status.playing, track: song));
    await settle();
    playback.set(state(Status.idle));
    await settle();
    expect(session.mediaItem.value, isNull);
  });
}
