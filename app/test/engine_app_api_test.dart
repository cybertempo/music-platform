import 'dart:async';
import 'dart:convert';

import 'package:app_api/app_api.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/api/engine_app_api.dart';
import 'package:music_app/api/engine_port.dart';
import 'package:music_app/platform/crash_log.dart';
import 'package:music_app/player/player_backend.dart';

TrackDto t(String id, {String source = 'ytmusic'}) => TrackDto(
  id: '$source:$id',
  title: 'Song $id',
  artist: 'Artist',
  artists: const [ArtistRefDto(id: 'ytmusic:UCa', name: 'Artist')],
  album: 'Album',
  albumId: 'ytmusic:MPREb_a',
  durationMs: BigInt.from(200000),
  artworkUrl: 'https://example.invalid/$id.jpg',
  source: source,
);

class FakePort implements EnginePort {
  final events$ = StreamController<EngineEventDto>.broadcast();
  final folders$ = StreamController<List<LocalFolderDto>>.broadcast();
  final addedPaths = <String>[];

  @override
  Stream<List<LocalFolderDto>> localFolderEvents() => folders$.stream;
  final localList = <TrackDto>[];
  int localReads = 0;
  @override
  List<TrackDto> localTracks() {
    localReads++;
    return localList;
  }

  @override
  Future<String> addLocalFolder(String path) async {
    check('addLocalFolder');
    addedPaths.add(path);
    return 'f1';
  }

  CreditsDto? creditsReply;
  @override
  Future<CreditsDto> songCredits(String trackId) async {
    check('songCredits $trackId');
    return creditsReply ??
        const CreditsDto(
          singers: [],
          composers: [],
          lyricists: [],
          credits: [],
          sourceLabel: '',
        );
  }

  LyricsDto? lyricsReply;
  @override
  Future<LyricsDto> lyrics(String trackId) async {
    check('lyrics $trackId');
    return lyricsReply ??
        const LyricsDto(lines: [], sourceLabel: '', instrumental: false);
  }

  @override
  Future<void> removeLocalFolder(String folderId) async =>
      check('removeLocalFolder $folderId');
  @override
  Future<void> rescanLocalFolder(String folderId) async =>
      check('rescanLocalFolder $folderId');
  final calls = <String>[];
  QueueDto queue = QueueDto(
    revision: BigInt.zero,
    entries: const [],
    shuffled: false,
    repeat: const RepeatDto.off(),
    end: const EndBehaviourDto.stop(),
    temporary: false,
  );
  Map<SearchKindDto, List<SourceResultsDto>> results = {};
  Completer<void>? searchGate;
  BridgeError? fail;
  String prefs = '{}';
  final likedIds = <String>[];

  void check(String call) {
    calls.add(call);
    if (fail case final f?) throw f;
  }

  @override
  Stream<EngineEventDto> events() => events$.stream;
  @override
  QueueDto queueSnapshot() => queue;
  @override
  Future<List<SourceResultsDto>> search(
    String text,
    SearchKindDto kind, {
    String? source,
    String? continuation,
  }) async {
    calls.add('search $text ${kind.name} $source $continuation');
    await searchGate?.future;
    return results[kind] ?? const [];
  }

  @override
  Future<TrackDto> track(String id) async => t(id.split(':').last);
  @override
  Future<AlbumDto> album(String id) async {
    check('album $id');
    return AlbumDto(
      id: id,
      title: 'Premam',
      artists: const [
        ArtistRefDto(id: 'ytmusic:UCa', name: 'Rajesh Murugesan'),
      ],
      year: 2015,
      artworkUrl: 'https://example.invalid/al.jpg',
      tracks: [t('a1'), t('a2'), t('a3')],
      totalDurationMs: BigInt.from(600000),
      truncated: false,
    );
  }

  @override
  Future<ArtistDto> artist(String id) async {
    check('artist $id');
    return ArtistDto(
      id: id,
      name: 'Rajesh Murugesan',
      topTracks: [t('top')],
      albums: const [
        AlbumSummaryDto(id: 'ytmusic:MPREb_x', title: 'Premam', year: 2015),
      ],
    );
  }

  @override
  Future<PlaylistDto> playlist(String id) async {
    check('playlist $id');
    return PlaylistDto(
      id: id,
      title: 'Mix',
      owner: 'YouTube Music',
      tracks: [t('p1'), t('p2'), t('p1')],
      totalDurationMs: BigInt.from(600000),
      truncated: false,
    );
  }

  @override
  Future<HomeDto> home() async {
    check('home');
    return HomeDto(
      shelves: [
        ShelfDto(
          id: 'me:recent',
          title: 'Recently played',
          items: [SearchItemDto.track(t('r1'))],
        ),
        const ShelfDto(
          id: 'ytmusic:new-releases',
          title: 'New releases',
          items: [
            SearchItemDto.album(
              id: 'ytmusic:MPREb_n',
              title: 'Fresh',
              artist: 'Someone',
              year: 2026,
            ),
          ],
        ),
      ],
      failures: const [SourceFailureDto(source: 'navidrome', error: blocked)],
    );
  }

  @override
  Future<void> playTracks(List<String> ids, int start) async =>
      check('playTracks ${ids.join(',')} $start');
  @override
  Future<void> playEntry(BigInt entryId) async => check('playEntry $entryId');
  @override
  void pause() => check('pause');
  @override
  void resume() => check('resume');
  @override
  void seek(int positionMs) => check('seek $positionMs');
  @override
  Future<void> next() async => check('next');
  @override
  Future<void> previous() async => check('previous');
  @override
  Future<void> saveTrack(String id) async => check('save $id');
  final savedIds = <String>[];
  @override
  List<String> savedTrackIds() => savedIds;
  String? problem;
  @override
  String? libraryProblem() => problem;
  @override
  Future<void> clearCache() async => check('clear cache');
  @override
  Future<BigInt> queuePlayNext(String trackId, int expectedRevision) async {
    check('playNext $trackId $expectedRevision');
    return BigInt.one;
  }

  @override
  Future<List<BigInt>> queueAdd(List<String> trackIds, int r) async {
    check('add $trackIds $r');
    return [BigInt.one];
  }

  @override
  void queueRemove(BigInt entryId, int r) => check('remove $entryId $r');
  @override
  void queueMove(BigInt entryId, int to, int r) =>
      check('move $entryId $to $r');
  @override
  void queuePin(BigInt entryId, bool pinned, int r) =>
      check('pin $entryId $pinned');
  @override
  void queueClear(int r) => check('clear $r');
  @override
  void queueSetRepeat(RepeatDto mode, int r) => check('repeat $mode');
  @override
  void queueSetShuffle(bool on, int r) => check('shuffle $on');
  @override
  void queueSetEndBehaviour(EndBehaviourDto end, int r) => check('end $end');
  @override
  Future<void> like(String trackId) async => check('like $trackId');
  @override
  void unlike(String trackId) => check('unlike $trackId');
  @override
  List<String> likedTrackIds() => likedIds;
  @override
  int blockTrack(String trackId) {
    check('block $trackId');
    return 7;
  }

  @override
  void unblock(int blockId) => check('unblock $blockId');
  @override
  String uiPrefsJson() => prefs;
  @override
  void setUiPref(String key, String? valueJson) {
    check('pref $key $valueJson');
    final m = jsonDecode(prefs) as Map<String, dynamic>;
    valueJson == null ? m.remove(key) : m[key] = jsonDecode(valueJson);
    prefs = jsonEncode(m);
  }
}

class FakeBackend implements PlayerBackend {
  final events$ = StreamController<BackendEvent>.broadcast();
  double? volume;
  @override
  Stream<BackendEvent> get events => events$.stream;
  @override
  Future<void> setVolume(double v) async => volume = v;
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
  Future<void> setFilters(String af) async {}
  @override
  Future<void> filterCommand(String label, String param, String value) async {}
  @override
  Future<void> dispose() async {}
}

SourceResultsDto page(
  String source,
  List<SearchItemDto> items, {
  String? next,
  BridgeError? error,
}) => SourceResultsDto(
  source: source,
  items: items,
  continuation: next,
  error: error,
);

const blocked = BridgeError(
  kind: 'blocked_by_provider',
  message: 'bot check',
  retryable: false,
);

void main() {
  late FakePort port;
  late FakeBackend backend;
  late EngineAppApi api;

  setUp(() {
    port = FakePort();
    backend = FakeBackend();
    api = EngineAppApi(
      port,
      player: backend,
      now: () => 1000,
      searchPause: Duration.zero,
    )..start();
  });

  Future<void> settle() => Future<void>.delayed(Duration.zero);

  test(
    'search shows songs and albums, then plays the results in order',
    () async {
      port.results = {
        SearchKindDto.tracks: [
          page('ytmusic', [
            SearchItemDto.track(t('a')),
            SearchItemDto.track(t('b')),
          ], next: 'p2'),
        ],
        SearchKindDto.albums: [
          page('ytmusic', [
            const SearchItemDto.album(
              id: 'ytmusic:MPREb_x',
              title: 'Premam',
              artist: 'Various',
              year: 2015,
            ),
          ]),
        ],
      };
      expect(
        await api.commands.search(commandId: '1', query: ' malare '),
        isA<Ack>(),
      );
      final s = api.search.current;
      expect(s.query, 'malare');
      expect(s.loading, isFalse);
      expect(s.hasMore, isTrue);
      expect([for (final g in s.groups) g.primary.title], ['Song a', 'Song b']);
      expect(s.groups.first.primary.sourceLabel, 'YouTube Music');
      expect(s.items.single.kind, MediaKind.album);
      expect(s.items.single.subtitle, 'Various · 2015');

      await api.commands.play(commandId: '2', trackId: 'ytmusic:b');
      expect(port.calls.last, 'playTracks ytmusic:a,ytmusic:b 1');
    },
  );

  test('load more appends the next page without duplicates', () async {
    port.results = {
      SearchKindDto.tracks: [
        page('ytmusic', [SearchItemDto.track(t('a'))], next: 'p2'),
      ],
    };
    await api.commands.search(
      commandId: '1',
      query: 'q',
      kind: SearchKind.songs,
    );
    port.results = {
      SearchKindDto.tracks: [
        page('ytmusic', [
          SearchItemDto.track(t('a')),
          SearchItemDto.track(t('c')),
        ]),
      ],
    };
    await api.commands.loadMore(commandId: '2', target: LoadTarget.search);
    expect(port.calls.last, 'search q tracks ytmusic p2');
    expect(
      [for (final g in api.search.current.groups) g.trackId()],
      ['ytmusic:a', 'ytmusic:c'],
    );
    expect(api.search.current.hasMore, isFalse);
  });

  test('a failing source shows its reason and the others still show', () async {
    port.results = {
      SearchKindDto.tracks: [
        page('ytmusic', const [], error: blocked),
        page('local', [SearchItemDto.track(t('x', source: 'local'))]),
      ],
    };
    await api.commands.search(
      commandId: '1',
      query: 'q',
      kind: SearchKind.songs,
    );
    final sources = {for (final s in api.sources.current) s.source: s};
    expect(
      sources['YouTube Music']!.reason,
      SourceDownReason.blocked_by_provider,
    );
    expect(sources['YouTube Music']!.savedPlayable, isTrue);
    expect(sources['On this device']!.reason, isNull);
    expect(
      api.search.current.groups.single.primary.sourceLabel,
      'On this device',
    );
  });

  test(
    'typing fast searches only the finished words, and remembers only them',
    () async {
      final typing = EngineAppApi(
        port,
        player: backend,
        searchPause: const Duration(milliseconds: 30),
      )..start();
      port.results = {
        SearchKindDto.tracks: [
          page('ytmusic', [SearchItemDto.track(t('gp'))]),
        ],
      };
      final replies = [
        for (final q in ['g', 'go', 'god', 'gods', 'gods plan'])
          typing.commands.search(
            commandId: q,
            query: q,
            kind: SearchKind.songs,
          ),
      ];
      for (final r in await Future.wait(replies)) {
        expect(r, isA<Ack>());
      }
      expect(port.calls.where((c) => c.startsWith('search ')).toList(), [
        'search gods plan tracks null null',
      ]);
      expect(typing.recentSearches.current, ['gods plan']);
    },
  );

  test('an older search finishing late is dropped', () async {
    port.searchGate = Completer();
    port.results = {
      SearchKindDto.tracks: [
        page('ytmusic', [SearchItemDto.track(t('old'))]),
      ],
    };
    final first = api.commands.search(
      commandId: '1',
      query: 'old',
      kind: SearchKind.songs,
    );
    await settle();
    expect(api.search.current.loading, isTrue);
    port.searchGate!.complete();
    port.searchGate = null;
    port.results = {
      SearchKindDto.tracks: [
        page('ytmusic', [SearchItemDto.track(t('new'))]),
      ],
    };
    await api.commands.search(
      commandId: '2',
      query: 'new',
      kind: SearchKind.songs,
    );
    await first;
    expect(api.search.current.query, 'new');
    expect(api.search.current.groups.single.primary.title, 'Song new');
  });

  test('queue and playback follow engine events', () async {
    port.queue = QueueDto(
      revision: BigInt.from(4),
      entries: [
        QueueEntryDto(
          entryId: BigInt.from(10),
          track: t('a'),
          origin: EntryOriginDto.manual,
          pinned: false,
        ),
        QueueEntryDto(
          entryId: BigInt.from(11),
          track: t('b'),
          origin: EntryOriginDto.radio,
          pinned: true,
        ),
      ],
      current: BigInt.from(11),
      shuffled: false,
      repeat: const RepeatDto.all(),
      end: const EndBehaviourDto.radio(),
      temporary: false,
    );
    port.events$.add(
      EngineEventDto.queueUpdated(seq: BigInt.one, revision: BigInt.from(4)),
    );
    port.events$.add(
      EngineEventDto.playbackStateChanged(
        seq: BigInt.two,
        state: PlaybackStateDto.playing,
      ),
    );
    backend.events$.add(const BackendPosition(Duration(seconds: 42)));
    await settle();
    final q = api.queue.current;
    expect(q.revision, 4);
    expect(q.currentIndex, 1);
    expect(q.entries[1].origin, Origin.radio);
    expect(q.entries[1].pinned, isTrue);
    expect(q.repeat.mode, RepeatMode.all);
    expect(q.endBehaviour, EndBehaviour.continueRadio);
    final p = api.playback.current;
    expect(p.status, Status.playing);
    expect(p.entryId, '11');
    expect(p.track!.title, 'Song b');
    expect(p.positionMs, 42000);
    expect(p.durationMs, 200000);
  });

  test('steady position ticks are not republished; a seek is', () async {
    var clock = 1000;
    final timed = EngineAppApi(
      port,
      player: backend,
      now: () => clock,
      searchPause: Duration.zero,
    )..start();
    port.events$.add(
      EngineEventDto.playbackStateChanged(
        seq: BigInt.one,
        state: PlaybackStateDto.playing,
      ),
    );
    await settle();
    var publishes = 0;
    timed.playback.changes.listen((_) => publishes++);
    // Ten ticks a second for five seconds, in step with the clock.
    for (var ms = 100; ms <= 5000; ms += 100) {
      clock = 1000 + ms;
      backend.events$.add(BackendPosition(Duration(milliseconds: ms)));
      await settle();
    }
    await settle();
    expect(publishes, 0);
    // A seek moves the player away from the clock.
    backend.events$.add(const BackendPosition(Duration(seconds: 60)));
    await settle();
    expect(publishes, 1);
    expect(timed.playback.current.positionMs, 60000);
    // Pausing two seconds later shows where the song stopped.
    clock += 2000;
    port.events$.add(
      EngineEventDto.playbackStateChanged(
        seq: BigInt.two,
        state: PlaybackStateDto.paused,
      ),
    );
    await settle();
    expect(timed.playback.current.positionMs, 62000);
    await timed.dispose();
  });

  test('a failed track shows the typed reason', () async {
    port.events$.add(
      EngineEventDto.playbackFailed(
        seq: BigInt.one,
        trackId: 'ytmusic:a',
        error: blocked,
      ),
    );
    await settle();
    expect(api.playback.current.status, Status.error);
    expect(api.playback.current.errorCode, ErrorCode.blocked_by_provider);
    port.events$.add(
      EngineEventDto.playbackStateChanged(
        seq: BigInt.two,
        state: PlaybackStateDto.loading,
      ),
    );
    await settle();
    expect(api.playback.current.errorCode, isNull);
  });

  test('engine refusals become typed rejections', () async {
    port.fail = const BridgeError(
      kind: 'stale_revision',
      message: 'queue changed',
      retryable: false,
    );
    final r = await api.commands.remove(
      commandId: '1',
      expectedRevision: 3,
      entryId: '10',
    );
    expect(r, isA<Rejected>());
    expect((r as Rejected).reason, ErrorCode.stale_revision);
    expect(port.calls.last, 'remove 10 3');
  });

  test(
    'volume is 0 to 100 in the contract and 0 to 1 for the player',
    () async {
      await api.commands.setVolume(commandId: '1', volume: 140);
      expect(backend.volume, 1.0);
      await api.commands.setVolume(commandId: '2', volume: 25);
      expect(backend.volume, 0.25);
      expect(api.playback.current.volume, 25);
    },
  );

  test('UI preferences are saved and loaded again', () async {
    await api.commands.setUiPref(
      commandId: '1',
      key: 'appearance.colourProfile',
      value: 'rose',
    );
    expect(api.uiPrefs.current['appearance.colourProfile'], 'rose');
    final again = EngineAppApi(port, player: backend)..start();
    expect(again.uiPrefs.current['appearance.colourProfile'], 'rose');
    await again.commands.removeUiPref(
      commandId: '2',
      key: 'appearance.colourProfile',
    );
    expect(again.uiPrefs.current, isEmpty);
  });

  test('likes and saves show up in the library and downloads', () async {
    await api.commands.like(commandId: '1', trackId: 'ytmusic:a');
    expect(api.library.current.likedSongs.single.liked, isTrue);
    await api.commands.save(commandId: '2', trackId: 'ytmusic:a');
    final tile = api.downloads.current.tiles.single;
    expect(tile.playlistId, offlineLibraryId);
    expect(tile.ready, 1);
    expect(tile.items.single.track.offlineState, OfflineState.ready);
    await api.commands.unlike(commandId: '3', trackId: 'ytmusic:a');
    expect(api.library.current.likedSongs, isEmpty);
  });

  test('a library that could not be opened is reported at start', () async {
    port.problem = 'disk I/O error';
    final again = EngineAppApi(port, player: backend)..start();
    await settle();
    expect(again.notices.current.single.textCode, contains('disk I/O error'));
    final d =
        again.diagnostics.current
            as Supported<List<({bool pass, String detail})>>;
    expect(d.value.first.pass, isFalse);
    expect(d.value.first.detail, contains('disk I/O error'));
  });

  test('clearing the temporary cache reaches the engine', () async {
    final r = await api.commands.clearTemporaryCache(commandId: '1');
    expect(r, isA<Ack>());
    expect(port.calls, contains('clear cache'));
  });

  test('saved and liked songs are listed again after a restart', () async {
    port.savedIds.add('ytmusic:a');
    port.likedIds.add('ytmusic:b');
    final again = EngineAppApi(port, player: backend)..start();
    await settle();
    expect(
      again.downloads.current.tiles.single.items.single.track.trackId,
      'ytmusic:a',
    );
    expect(again.library.current.likedSongs.single.trackId, 'ytmusic:b');
  });

  test(
    'local files list fills in when a scan finishes, not per tick',
    () async {
      LocalFolderDto folder(int count, bool scanning) => LocalFolderDto(
        folderId: 'f1',
        displayLabel: 'Music',
        trackCount: count,
        lastScanMs: null,
        scanning: scanning,
        progress: scanning ? 0.5 : 1.0,
        errors: const [],
      );
      port.folders$.add([folder(0, false)]);
      await settle();
      expect(api.library.current.localFiles, isEmpty);
      port.localList.addAll([t('a', source: 'local'), t('b', source: 'local')]);
      for (var i = 0; i < 5; i++) {
        port.folders$.add([folder(i, true)]);
        await settle();
      }
      final readsWhileScanning = port.localReads;
      port.folders$.add([folder(2, false)]);
      await settle();
      expect(port.localReads, readsWhileScanning + 1);
      expect(api.library.current.localFiles.map((t) => t.trackId), [
        'local:a',
        'local:b',
      ]);
      port.folders$.add([folder(2, false)]);
      await settle();
      expect(
        port.localReads,
        readsWhileScanning + 1,
        reason: 'nothing changed',
      );
    },
  );

  test('music folders follow the engine and the commands reach it', () async {
    port.folders$.add([
      LocalFolderDto(
        folderId: 'f1',
        displayLabel: 'Music',
        trackCount: 12,
        lastScanMs: 5000,
        scanning: true,
        progress: 0.5,
        errors: const ['unreadable_files:2'],
      ),
    ]);
    await settle();
    final f = api.localFolders.current.single;
    expect(f.folderId, 'f1');
    expect(f.displayLabel, 'Music');
    expect(f.trackCount, 12);
    expect(f.lastScan, 5000);
    expect(f.scanning, isTrue);
    expect(f.progress, 0.5);
    expect(f.errors, ['unreadable_files:2']);

    expect(
      await api.commands.rescanLocalFolder(commandId: '1', folderId: 'f1'),
      isA<Ack>(),
    );
    expect(
      await api.commands.removeLocalFolder(commandId: '2', folderId: 'f1'),
      isA<Ack>(),
    );
    expect(
      port.calls,
      containsAll(['rescanLocalFolder f1', 'removeLocalFolder f1']),
    );

    port.fail = const BridgeError(
      kind: 'not_found',
      message: 'No such folder.',
      retryable: false,
    );
    final r = await api.commands.rescanLocalFolder(
      commandId: '3',
      folderId: 'x',
    );
    expect((r as Rejected).reason, ErrorCode.not_found);
  });

  test('adding a folder needs a picker; cancelling is not an error', () async {
    // No picker (Android today): unsupported.
    final none = await api.commands.addLocalFolder(commandId: '1');
    expect((none as Rejected).reason, ErrorCode.unsupported);

    String? chosen = '/Users/me/Music/Old';
    final withPicker = EngineAppApi(
      port,
      player: backend,
      pickFolder: () async => chosen,
    )..start();
    expect(
      await withPicker.commands.addLocalFolder(commandId: '2'),
      isA<Ack>(),
    );
    expect(port.addedPaths, ['/Users/me/Music/Old']);

    chosen = null;
    final cancelled = await withPicker.commands.addLocalFolder(commandId: '3');
    expect((cancelled as Rejected).reason, ErrorCode.cancelled);
    expect(port.addedPaths, hasLength(1));
  });

  test('opening an album fills it in and plays from the tapped row', () async {
    expect(api.album('ytmusic:MPREb_x').current, isNull);
    expect(
      await api.commands.openAlbum(commandId: '1', albumId: 'ytmusic:MPREb_x'),
      isA<Ack>(),
    );
    final a = api.album('ytmusic:MPREb_x').current!;
    expect(a.title, 'Premam');
    expect(a.year, 2015);
    expect(a.artists, ['Rajesh Murugesan']);
    expect(a.tracks.map((x) => x.trackId), [
      'ytmusic:a1',
      'ytmusic:a2',
      'ytmusic:a3',
    ]);
    expect(a.totalDuration, 600000);

    await api.commands.playCollection(
      commandId: '2',
      kind: 'album',
      id: 'ytmusic:MPREb_x',
      startIndex: 1,
      shuffle: false,
    );
    expect(port.calls.last, 'playTracks ytmusic:a1,ytmusic:a2,ytmusic:a3 1');
  });

  test('playing a playlist that was never opened loads it first', () async {
    await api.commands.playCollection(
      commandId: '1',
      kind: 'playlist',
      id: 'ytmusic:PLx',
      startIndex: 0,
      shuffle: true,
    );
    expect(port.calls, [
      'playlist ytmusic:PLx',
      'playTracks ytmusic:p1,ytmusic:p2,ytmusic:p1 0',
      'shuffle true',
    ]);
    final p = api.playlist('ytmusic:PLx').current!;
    // The same song twice still gets two distinct rows.
    expect(p.entries.map((e) => e.entryId).toSet().length, 3);
    expect(p.owner, 'YouTube Music');
  });

  test('an artist page shows top songs and openable albums', () async {
    await api.commands.openArtist(commandId: '1', artistId: 'ytmusic:UCa');
    final a = api.artist('ytmusic:UCa').current!;
    expect(a.name, 'Rajesh Murugesan');
    expect(a.topTracks.single.trackId, 'ytmusic:top');
    final album = a.albums.single;
    expect(album.kind, MediaKind.album);
    expect(album.id, 'ytmusic:MPREb_x');
    expect(album.title, 'Premam');
    expect(album.subtitle, '2015');
  });

  test('a failed open is rejected and leaves the page empty', () async {
    port.fail = blocked;
    final r = await api.commands.openAlbum(
      commandId: '1',
      albumId: 'ytmusic:x',
    );
    expect((r as Rejected).reason, ErrorCode.blocked_by_provider);
    expect(api.album('ytmusic:x').current, isNull);
  });

  test('lyrics are fetched once and fill in when found', () async {
    port.lyricsReply = const LyricsDto(
      plain: 'one\ntwo',
      lines: [
        LyricLineDto(startMs: 1000, text: 'one'),
        LyricLineDto(startMs: 2000, text: 'two'),
      ],
      sourceLabel: 'LRCLIB',
      instrumental: false,
    );
    final read = api.lyrics('ytmusic:a');
    expect(read.current.lines, isEmpty);
    await settle();
    expect(read.current.lines.map((l) => l.startMs), [1000, 2000]);
    expect(read.current.sourceLabel, 'LRCLIB');
    expect(api.lyrics('ytmusic:a'), same(read));
    expect(port.calls.where((c) => c == 'lyrics ytmusic:a'), hasLength(1));
  });

  test('a failed lyrics lookup is tried again on the next read', () async {
    port.fail = blocked;
    final read = api.lyrics('ytmusic:b');
    await settle();
    expect(read.current.lines, isEmpty);
    port.fail = null;
    port.lyricsReply = const LyricsDto(
      plain: 'words',
      lines: [],
      sourceLabel: 'LRCLIB',
      instrumental: false,
    );
    api.lyrics('ytmusic:b');
    await settle();
    expect(read.current.plain, 'words');
  });

  test('home shows personal and source rows, and says which failed', () async {
    expect(api.home.current, isEmpty);
    expect(await api.commands.loadHome(commandId: '1'), isA<Ack>());
    final h = api.home.current;
    expect(h.map((s) => s.shelfId), [
      'me:recent',
      'ytmusic:new-releases',
      'navidrome:unavailable',
    ]);
    expect(h[0].kind, 'personal');
    final song = h[0].items.single;
    expect(song.kind, MediaKind.track);
    expect(song.track!.trackId, 'ytmusic:r1');
    expect(h[1].items.single.kind, MediaKind.album);
    expect(h[1].items.single.subtitle, 'Someone · 2026');
    expect(h[2].error, ErrorCode.blocked_by_provider);
    expect(h[2].items, isEmpty);
  });

  test('track details show the song at once and credits when found', () async {
    port.creditsReply = const CreditsDto(
      singers: ['Vijay Yesudas'],
      composers: ['Rajesh Murugesan'],
      lyricists: ['Shabareesh Varma'],
      credits: ['Someone (producer)'],
      year: 2015,
      genre: 'film',
      language: 'mal',
      sourceLabel: 'MusicBrainz',
    );
    final read = api.trackDetails('ytmusic:a');
    expect(read.current, isNull);
    await settle();
    final d = read.current!;
    expect(d.title, isNotEmpty);
    expect(d.singers, ['Vijay Yesudas']);
    expect(d.composers, ['Rajesh Murugesan']);
    expect(d.lyricists, ['Shabareesh Varma']);
    expect(d.credits, ['Someone (producer)']);
    expect(d.year, 2015);
    expect(d.language, 'mal');
    expect(api.trackDetails('ytmusic:a'), same(read));
    expect(port.calls.where((c) => c == 'songCredits ytmusic:a'), hasLength(1));
  });

  test(
    'crash reports: listed in diagnostics, exported redacted, cancel',
    () async {
      expect(api.diagnostics.current, isA<Unsupported<Object>>());
      expect(
        (await api.commands.exportDiagnostics(
          commandId: '0',
        ) as Rejected).reason,
        ErrorCode.unsupported,
      );

      String? exported;
      var accept = true;
      final withLog = EngineAppApi(
        port,
        player: backend,
        appVersion: '0.1.0',
        osLabel: 'android 16',
        crashEntries: () async => const [
          CrashEntry(
            kind: 'Closed unexpectedly (native crash)',
            timeMs: 1000,
            text: 'signal 11 near https://rr1.googlevideo.com/v?sig=SECRET',
          ),
        ],
        exportText: (t) async {
          exported = t;
          return accept;
        },
      )..start();
      await settle();
      final d =
          (withLog.diagnostics.current as Supported).value
              as List<({bool pass, String detail})>;
      expect(d.single.pass, isFalse);
      expect(
        d.single.detail,
        startsWith('Closed unexpectedly (native crash) · '),
      );

      expect(
        await withLog.commands.exportDiagnostics(commandId: '1'),
        isA<Ack>(),
      );
      expect(exported, contains('signal 11'));
      expect(exported, isNot(contains('SECRET')));

      accept = false;
      final r = await withLog.commands.exportDiagnostics(commandId: '2');
      expect((r as Rejected).reason, ErrorCode.cancelled);
    },
  );

  test('a refused music permission asks for it; settings can open', () async {
    final denied = EngineAppApi(
      port,
      player: backend,
      pickFolder: () async => throw const MusicAccessDenied(),
    )..start();
    final r = await denied.commands.addLocalFolder(commandId: '1');
    expect((r as Rejected).reason, ErrorCode.permission_needed);
    expect(port.addedPaths, isEmpty);
    expect(
      (await denied.commands.openSystemSetting(
        commandId: '2',
        setting: 'localFiles',
      ) as Rejected).reason,
      ErrorCode.unsupported,
    );

    final opened = <String>[];
    final withSettings = EngineAppApi(
      port,
      player: backend,
      openSetting: (s) async {
        opened.add(s);
        return true;
      },
    )..start();
    expect(
      await withSettings.commands.openSystemSetting(
        commandId: '3',
        setting: 'localFiles',
      ),
      isA<Ack>(),
    );
    expect(opened, ['localFiles']);
    expect(
      (await withSettings.commands.openSystemSetting(
        commandId: '4',
        setting: 'wifi',
      ) as Rejected).reason,
      ErrorCode.invalid,
    );
  });

  test('features not built yet say so', () async {
    final r = await api.commands.setEq(commandId: '1', enabled: true);
    expect((r as Rejected).reason, ErrorCode.unsupported);
    expect(api.pulse.current, isA<Unsupported<Pulse>>());
    expect(api.home.current, isEmpty);
  });
}

extension on SearchGroup {
  String trackId() => primary.trackId;
}
