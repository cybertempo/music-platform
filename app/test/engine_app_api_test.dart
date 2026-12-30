import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:app_api/app_api.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart'
    as frb;
import 'package:flutter_test/flutter_test.dart';
import 'package:audio_session/audio_session.dart';
import 'package:music_app/api/check_volume.dart';
import 'package:music_app/api/engine_app_api.dart';
import 'package:music_app/api/engine_port.dart';
import 'package:music_app/api/value.dart';
import 'package:music_app/platform/audio_focus.dart';
import 'package:music_app/platform/beep_player.dart';
import 'package:music_app/platform/connection.dart';
import 'package:music_app/platform/crash_log.dart';
import 'package:music_app/platform/phone_volume.dart';
import 'package:music_app/player/master_volume.dart';
import 'package:music_app/player/player_backend.dart';

import 'audio_focus_test.dart' show FakeEvents;

class FakePhone implements PhoneVolume {
  String output = 'buds';
  int step = 5;
  void Function(int)? onSet;
  @override
  Future<VolumeStep?> read() async => (output: output, step: step, top: 20);
  @override
  Future<void> set(int v) async {
    step = v;
    onSet?.call(v);
  }
}

class FakeBeeps implements BeepPlayer {
  final heard = <int>[];
  final done = <void Function()>[];
  int stops = 0;
  bool broken = false;
  @override
  Future<void> play(Uint8List wav, {required void Function() onDone}) async {
    if (broken) throw StateError('no sound');
    heard.add(wav.length);
    done.add(onDone);
  }

  @override
  Future<void> stop() async => stops++;
}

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

class FakeConnection implements ConnectionEvents {
  final changes$ = StreamController<bool>.broadcast();
  Completer<bool> now = Completer();
  @override
  Stream<bool> get changes => changes$.stream;
  @override
  Future<bool> onMobileData() => now.future;
}

class FakePort implements EnginePort {
  Completer<void>? albumDelay, likeDelay, playDelay;
  Completer<HomeDto>? homeDelay;
  var saverMode = DataSaverModeDto.off;
  var wifiOnly = false;
  var mobile = false;
  @override
  DataSaverDto dataSaver() => DataSaverDto(
    mode: saverMode,
    wifiOnlySaves: wifiOnly,
    active:
        saverMode == DataSaverModeDto.always ||
        saverMode == DataSaverModeDto.mobileData && mobile,
  );
  @override
  Future<void> setDataSaver(DataSaverModeDto mode) async {
    check('setDataSaver');
    saverMode = mode;
  }

  @override
  Future<void> setWifiOnlySaves(bool on) async => wifiOnly = on;
  @override
  Future<void> setOnMobileData(bool on) async => mobile = on;

  var features = {'lyrics', 'downloads', 'equalizer'};
  var lyricsOn = true;
  @override
  Set<String> enabledFeatures() => features;
  @override
  bool lyricsEnabled() => lyricsOn;
  @override
  void setLyricsEnabled(bool on) => lyricsOn = on;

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

  final tuning$ = StreamController<TuningDto>.broadcast();
  Completer<void>? tuningGate;
  @override
  Stream<TuningDto> tuningEvents() => tuning$.stream;
  @override
  void tuningSetOutput(String id, String name, String kind) =>
      check('tuningSetOutput $id');
  @override
  Future<List<HeadphoneDto>> tuningSearch(String query) async {
    check('tuningSearch $query');
    await tuningGate?.future;
    return [
      HeadphoneDto(name: query, form: HeadphoneFormDto.inEar, source: 'x'),
    ];
  }

  @override
  Future<List<HeadphoneDto>> tuningGuess() async {
    check('tuningGuess');
    return const [
      HeadphoneDto(name: 'Guess', form: HeadphoneFormDto.overEar, source: 'x'),
    ];
  }

  @override
  Future<List<HeadphoneSuggestionDto>> tuningSuggest(
    String? device,
    HeadphoneFormDto form,
  ) async {
    check('tuningSuggest $device ${form.name}');
    return const [
      HeadphoneSuggestionDto(
        name: 'Ref',
        beforeDb: 3,
        afterDb: 1,
        bassLimited: true,
      ),
    ];
  }

  @override
  Future<void> tuningApply(String? device, String? target, bool mine) async =>
      check('tuningApply $device $target $mine');
  @override
  void tuningSetEnabled(bool on) => check('tuningSetEnabled $on');
  @override
  void tuningSetMode(TuningModeDto mode) => check('tuningSetMode ${mode.name}');
  @override
  void tuningCompare(bool original) => check('tuningCompare $original');
  @override
  void tuningRemove() => check('tuningRemove');
  @override
  void tuningSetSpeaker(bool speaker) => check('tuningSetSpeaker $speaker');
  @override
  Future<void> tuningTestStart() async => check('tuningTestStart');
  @override
  void tuningTestPlay(bool sideB) => check('tuningTestPlay $sideB');
  @override
  Future<void> tuningTestAnswer(TuningAnswerDto answer) async =>
      check('tuningTestAnswer ${answer.name}');
  @override
  void tuningTestUndo() => check('tuningTestUndo');
  @override
  void tuningTestCancel() => check('tuningTestCancel');
  @override
  void hearingStart() => check('hearingStart');
  int beepsLeft = 2;
  @override
  Uint8List? hearingBeep() => beepsLeft == 0 ? null : Uint8List(beepsLeft);
  @override
  void hearingAnswer(bool heard) {
    check('hearingAnswer $heard');
    beepsLeft--;
  }

  @override
  void hearingVolumeChanged() => check('hearingVolumeChanged');
  @override
  void hearingCancel() => check('hearingCancel');
  @override
  void hearingSetEnabled(bool on) => check('hearingSetEnabled $on');
  @override
  void hearingRemove() => check('hearingRemove');
  @override
  void loudnessPlayed(double secs, double? volumeDb) =>
      check('loudnessPlayed $secs $volumeDb');
  @override
  void loudnessSetWarnings(bool on, double limitDb) =>
      check('loudnessSetWarnings $on $limitDb');
  @override
  void loudnessDismiss() => check('loudnessDismiss');

  final eq$ = StreamController<EqDto>.broadcast();
  @override
  Stream<EqDto> eqEvents() => eq$.stream;
  @override
  void eqSetOutput(String id) => check('eqSetOutput $id');
  @override
  void eqSetEnabled(bool on) => check('eqSetEnabled $on');
  @override
  void eqSelect(String name) => check('eqSelect $name');
  @override
  void eqSetBand(int index, double gainDb) => check('eqSetBand $index $gainDb');
  @override
  void eqSave() => check('eqSave');
  @override
  void eqSetPreamp(double db) => check('eqSetPreamp $db');
  @override
  void eqSetAutoHeadroom(bool on) => check('eqSetAutoHeadroom $on');
  @override
  void eqSetBypass(bool on) => check('eqSetBypass $on');
  @override
  void eqAssign(String outputId, String profile) =>
      check('eqAssign $outputId $profile');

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

  Completer<LyricsDto>? lyricsGate;
  LyricsDto? lyricsReply;
  @override
  Future<LyricsDto> lyrics(String trackId) async {
    check('lyrics $trackId');
    if (lyricsGate != null) return lyricsGate!.future;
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
    linked: const [],
    groups: const [],
  );
  Map<SearchKindDto, List<SourceResultsDto>> results = {};
  Completer<void>? searchGate;
  BridgeError? fail;
  String prefs = '{}';
  final likedIds = <String>[];

  @override
  Future<void> queueInsertAfter(
    BigInt entryId,
    List<String> trackIds,
    int expectedRevision,
  ) async => check('insertAfter $entryId $trackIds $expectedRevision');
  @override
  Future<void> queueAddCollection(
    String id, {
    required bool isAlbum,
    BigInt? after,
  }) async => check('addCollection $id album:$isAlbum $after');
  @override
  void queueSetPoint(QueuePointDto? point, int expectedRevision) => check(
    'point ${switch (point) {
      null => 'none',
      QueuePointDto_StopAfter(:final field0) => 'stop $field0',
      QueuePointDto_LoopTo(:final field0) => 'loop $field0',
      QueuePointDto_StopAfterGroup(:final field0) => 'stopGroup $field0',
      QueuePointDto_LoopGroup(:final field0) => 'loopGroup $field0',
    }} $expectedRevision',
  );
  @override
  Future<BigInt> linkPlaylist(String id) async {
    check('link $id');
    return BigInt.from(7);
  }

  @override
  void unlinkPlaylist(BigInt linkId, int expectedRevision) =>
      check('unlink $linkId $expectedRevision');
  @override
  void moveLinkedPlaylist(BigInt linkId, int to, int expectedRevision) =>
      check('moveLink $linkId $to $expectedRevision');

  /// Like the engine: an edit shows only once the list is read again.
  final lists = <String, LibraryPlaylistDto>{};
  final deleted = <String, LibraryPlaylistDto>{};
  void putList(
    String id, {
    bool own = true,
    int revision = 0,
    String title = 'Mine',
    List<LibraryEntryDto> entries = const [],
  }) => lists[id] = LibraryPlaylistDto(
    id: id,
    title: title,
    description: '',
    own: own,
    revision: BigInt.from(revision),
    entries: entries,
    groups: listGroups,
  );
  List<PlaylistGroupDto> listGroups = const [];
  @override
  Future<List<LibraryPlaylistDto>> libraryPlaylists() async =>
      lists.values.toList();
  @override
  Future<String> createPlaylist(String name, List<String> trackIds) async {
    check('create $name $trackIds');
    putList('library:1', title: name);
    return 'library:1';
  }

  @override
  void renamePlaylist(String id, String name) {
    check('rename $id $name');
    putList(id, title: name, revision: 1);
  }

  @override
  void setPlaylistDescription(String id, String text) =>
      check('describe $id $text');
  @override
  void deletePlaylist(String id) {
    check('delete $id');
    deleted[id] = lists.remove(id)!;
  }

  @override
  void undoDeletePlaylist(String id) {
    check('undoDelete $id');
    lists[id] = deleted.remove(id)!;
  }

  @override
  Future<void> addToPlaylist(
    String id,
    List<String> trackIds,
    int expectedRevision,
  ) async {
    check('addTo $id $trackIds $expectedRevision');
    putList(
      id,
      revision: 1,
      entries: [
        for (final (i, x) in trackIds.indexed)
          LibraryEntryDto(entryId: 10 + i, track: t(x.split(':').last)),
      ],
    );
  }

  @override
  void removeFromPlaylist(String id, List<int> entryIds, int revision) =>
      check('removeFrom $id $entryIds $revision');
  @override
  void movePlaylistEntry(String id, int entryId, int to, int revision) =>
      check('moveIn $id $entryId $to $revision');
  @override
  void movePlaylistEntries(String id, List<int> ids, int to, int revision) =>
      check('moveSeveralIn $id $ids $to $revision');
  @override
  void shufflePlaylistEntries(String id, List<int> ids, int r) =>
      check('mixIn $id $ids $r');
  @override
  BigInt groupPlaylistEntries(String id, List<int> ids, int r) {
    check('groupIn $id $ids $r');
    return BigInt.from(3);
  }

  @override
  void ungroupPlaylistEntries(String id, BigInt g, List<int>? ids, int r) =>
      check('ungroupIn $id $g $ids $r');
  @override
  void renamePlaylistGroup(String id, BigInt g, String name, int r) =>
      check('nameGroupIn $id $g $name $r');
  @override
  void undoPlaylistEdit(String id, int r) => check('undoIn $id $r');
  @override
  void queueGroupLikePlaylist(String id) => check('groupLike $id');
  @override
  Future<String> duplicatePlaylist(String id) async {
    check('duplicate $id');
    putList('library:2', title: 'Copy');
    return 'library:2';
  }

  @override
  Future<void> followPlaylist(String id) async {
    check('follow $id');
    putList(
      id,
      own: false,
      title: 'Online',
      entries: [
        LibraryEntryDto(track: t('p1')),
        LibraryEntryDto(track: t('p1')),
      ],
    );
  }

  @override
  void unfollowPlaylist(String id) {
    check('unfollow $id');
    lists.remove(id);
  }

  final dislikedIds = <String>[];
  @override
  Future<void> dislike(String trackId) async {
    check('dislike $trackId');
    if (savedMoment != null) return; // It counts only there.
    dislikedIds.add(trackId);
    _dropLikes(trackId);
  }

  @override
  void undislike(String trackId) {
    check('undislike $trackId');
    dislikedIds.remove(trackId);
  }

  @override
  List<String> dislikedTrackIds() => dislikedIds;

  void check(String call) {
    calls.add(call);
    if (fail case final f?) throw f;
  }

  @override
  Stream<EngineEventDto> events() => events$.stream;
  @override
  QueueDto queueSnapshot() => queue;
  int position = 0;
  @override
  int playbackPosition() => position;
  @override
  void saveSession() => check('saveSession');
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
    if (albumDelay != null) await albumDelay!.future;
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
    if (homeDelay != null) return homeDelay!.future;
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

  var savedTaste = const TasteDto(
    status: TasteStatusDto.needed,
    languages: [],
    artists: [],
    familiarPercent: 69,
  );
  void _taste({
    TasteStatusDto? status,
    List<String>? languages,
    List<TasteArtistDto>? artists,
    int? percent,
  }) => savedTaste = TasteDto(
    status: status ?? savedTaste.status,
    languages: languages ?? savedTaste.languages,
    artists: artists ?? savedTaste.artists,
    familiarPercent: percent ?? savedTaste.familiarPercent,
  );
  @override
  List<TasteLanguageDto> tasteLanguages() => const [
    TasteLanguageDto(code: 'ml', name: 'Malayalam', nativeName: 'മലയാളം'),
    TasteLanguageDto(code: 'ta', name: 'Tamil', nativeName: 'தமிழ்'),
  ];
  @override
  TasteDto taste() => savedTaste;
  @override
  void setTasteLanguages(List<String> codes) {
    check('tasteLanguages $codes');
    _taste(languages: codes);
  }

  @override
  void setTasteArtist(TasteArtistDto artist, bool on) {
    check('tasteArtist ${artist.id} $on');
    _taste(
      artists: [
        ...savedTaste.artists.where((a) => a.id != artist.id),
        if (on) artist,
      ],
    );
  }

  @override
  void endTasteSetup({required bool skipped}) {
    check('endTaste $skipped');
    _taste(status: skipped ? TasteStatusDto.skipped : TasteStatusDto.done);
  }

  @override
  void setFamiliarPercent(int percent) {
    check('familiar $percent');
    _taste(percent: percent);
  }

  MomentDto? savedMoment;
  Completer<void>? momentGate;
  @override
  MomentDto? moment() => savedMoment;
  @override
  List<String> understandMoment(String text) => text.split(' ');
  @override
  List<String> momentExamples() => const ['celebration'];
  @override
  Future<void> startMomentFromWords(String text) async {
    await momentGate?.future;
    check('moment $text');
    savedMoment = MomentDto(
      text: text,
      understood: understandMoment(text),
      loose: true,
      picks: const [],
    );
  }

  @override
  Future<void> startMomentFromSongs(List<String> ids) async {
    check('momentSongs ${ids.join(',')}');
    savedMoment = MomentDto(
      understood: const [],
      loose: false,
      picks: [for (final i in ids) t(i)],
    );
  }

  @override
  void stopMoment() {
    check('stopMoment');
    savedMoment = null;
  }

  static TasteArtistDto person(String id, [String kind = 'cover']) =>
      TasteArtistDto(id: id, name: id, artworkUrl: 'https://$kind.invalid/$id');
  @override
  Future<List<TasteArtistDto>> suggestedArtists() async {
    check('suggestedArtists');
    return [person('a'), person('b')];
  }

  @override
  Future<List<TasteArtistDto>> similarArtists(String id) async {
    check('similar $id');
    return [person('b'), person('$id-like')];
  }

  @override
  Future<TasteArtistDto> artistPhoto(String id) async {
    check('photo $id');
    return person(id, 'photo');
  }

  @override
  Future<void> playTracks(List<String> ids, int start) async {
    check('playTracks ${ids.join(',')} $start');
    if (playDelay != null) await playDelay!.future;
  }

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
  void queueMoveEntries(List<BigInt> entries, int to, int r) =>
      check('moveSeveral $entries $to $r');
  @override
  void queueRemoveEntries(List<BigInt> entries, int r) =>
      check('removeSeveral $entries $r');
  @override
  void queueUndoEdit(int r) => check('undoEdit $r');
  @override
  void queueShuffleEntries(List<BigInt> entries, int r) =>
      check('mix $entries $r');
  @override
  void queueRenameGroup(BigInt groupId, String name, int r) =>
      check('nameGroup $groupId $name $r');
  @override
  BigInt queueGroup(List<BigInt> entries, GroupPointDto point, int r) {
    check('group $entries ${point.name} $r');
    return BigInt.from(9);
  }

  @override
  void queueUngroup(BigInt groupId, List<BigInt>? entries, int r) =>
      check('ungroup $groupId $entries $r');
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
  Future<void> like(String trackId) async {
    check('like $trackId');
    if (likeDelay != null) await likeDelay!.future;
    dislikedIds.remove(trackId);
    if (!likedIds.any((id) => _same(id, trackId))) likedIds.insert(0, trackId);
  }

  /// Uploads of one recording, as the engine would recognise them.
  Set<String> uploads = const {};
  bool _same(String a, String b) =>
      a == b || uploads.contains(a) && uploads.contains(b);
  void _dropLikes(String trackId) =>
      likedIds.removeWhere((id) => _same(id, trackId));

  Completer<void>? likedDelay;
  @override
  Future<List<String>> likedAmong(List<String> trackIds) async {
    final found = [
      for (final t in trackIds)
        if (likedIds.any((id) => _same(id, t))) t,
    ];
    await likedDelay?.future;
    return found;
  }

  @override
  Future<void> unlike(String trackId) async {
    check('unlike $trackId');
    _dropLikes(trackId);
  }

  @override
  List<String> likedTrackIds() => likedIds;
  @override
  int blockTrack(String trackId) {
    check('block $trackId');
    return 7;
  }

  @override
  void unblock(int blockId) => check('unblock $blockId');
  final blocks = <({String trackId, int blockId, int createdAt})>[];
  @override
  List<({String trackId, int blockId, int createdAt})> trackBlocks() => blocks;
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
  int pauses = 0;
  @override
  Stream<BackendEvent> get events => events$.stream;
  @override
  BackendStateChanged get state => const BackendStateChanged(
    playing: false,
    buffering: false,
    completed: false,
  );
  @override
  Future<void> setVolume(double v) async {
    volume = v;
    onVolume?.call(v);
    if (delay != null) await delay!.future;
  }

  Completer<void>? delay;
  void Function(double)? onVolume;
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
  Future<void> pause() async => pauses++;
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
  late MasterVolume volume;

  setUp(() {
    port = FakePort();
    backend = FakeBackend();
    api = EngineAppApi(
      port,
      player: backend,
      volume: volume = MasterVolume(),
      now: () => 1000,
      searchPause: Duration.zero,
    )..start();
  });

  Future<void> settle() => Future<void>.delayed(Duration.zero);

  test(
    'results of old searches are forgotten, songs in a list are not',
    () async {
      await settle();
      await api.commands.like(commandId: 'l', trackId: 'ytmusic:liked');
      final kept = {...api.liked, ...api.saved};
      await api.loadTrackDetails(kept);
      api.refreshQueue();
      for (var q = 0; q < 200; q++) {
        api.applySearch(
          [
            page('ytmusic', [
              for (var i = 0; i < 50; i++) SearchItemDto.track(t('page$q-$i')),
            ]),
          ],
          query: 'page$q',
          kind: SearchKind.songs,
          append: false,
        );
      }
      expect(api.tracks.length, lessThan(4 * EngineAppApi.spareTracks));
      expect(api.tracks.keys, containsAll(api.searchTrackIds));
      expect(kept, isNotEmpty);
      expect(api.tracks.keys, containsAll(kept));
    },
  );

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

  test('clearing the search drops what is still on its way', () async {
    port.searchGate = Completer();
    port.results = {
      SearchKindDto.tracks: [
        page('ytmusic', [SearchItemDto.track(t('old'))]),
      ],
    };
    Future<Reply> search(String q) =>
        api.commands.search(commandId: q, query: q, kind: SearchKind.songs);
    final first = search('old');
    await settle();
    await search('');
    port.searchGate!.complete();
    await first;
    expect(api.search.current.query, '');
    expect(api.searchTrackIds, isEmpty);
    expect(api.recentSearches.current, isEmpty);
  });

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
      linked: const [],
      groups: const [],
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

  group('after the app was closed', () {
    late EngineAppApi again;

    setUp(() async {
      port.queue = QueueDto(
        revision: BigInt.one,
        entries: [
          QueueEntryDto(
            entryId: BigInt.from(7),
            track: t('a'),
            origin: EntryOriginDto.manual,
            pinned: false,
          ),
        ],
        current: BigInt.from(7),
        shuffled: false,
        repeat: const RepeatDto.off(),
        end: const EndBehaviourDto.stop(),
        temporary: false,
        linked: const [],
        groups: const [],
      );
      port.position = 47000;
      again = EngineAppApi(port, player: backend, now: () => 1000)..start();
    });
    tearDown(() => again.dispose());

    Future<void> state(PlaybackStateDto s) async {
      port.events$.add(
        EngineEventDto.playbackStateChanged(seq: BigInt.one, state: s),
      );
      await settle();
    }

    test(
      'the song shows the place it was left at, also while it loads',
      () async {
        expect(again.playback.current.track!.title, 'Song a');
        expect(again.playback.current.positionMs, 47000);
        // The new player has nothing loaded.
        backend.events$.add(const BackendPosition(Duration.zero));
        await settle();
        expect(again.playback.current.positionMs, 47000);
        await state(PlaybackStateDto.loading);
        expect(again.playback.current.positionMs, 47000);
      },
    );

    test('a failed song keeps its place', () async {
      await state(PlaybackStateDto.loading);
      await state(PlaybackStateDto.error);
      expect(again.playback.current.positionMs, 47000);
    });

    test('moving in the song shows before it is loaded', () async {
      await again.commands.seek(commandId: 'c', ms: 90000);
      expect(again.playback.current.positionMs, 90000);
      await again.commands.seekBy(commandId: 'd', ms: -10000);
      expect(again.playback.current.positionMs, 80000);
      expect(port.calls, containsAll(['seek 90000', 'seek 80000']));
    });

    test('the place is saved when the window goes out of sight', () {
      again.onHidden();
      expect(port.calls, contains('saveSession'));
      port.fail = blocked;
      again.onHidden(); // Doesn't throw.
    });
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
      LimitedBackend(backend, volume);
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

  test('a like shows on every open page without playing the song', () async {
    final c = api.commands;
    await c.loadHome(commandId: 'h');
    await c.openAlbum(commandId: '1', albumId: 'ytmusic:al');
    await c.openArtist(commandId: '2', artistId: 'ytmusic:UC');
    await c.openPlaylist(commandId: '3', playlistId: 'ytmusic:pl');
    List<bool> marks() => [
      api.album('ytmusic:al').current!.tracks[1].liked,
      api.artist('ytmusic:UC').current!.topTracks.single.liked,
      api.playlist('ytmusic:pl').current!.entries[0].track.liked,
      api.playlist('ytmusic:pl').current!.entries[2].track.liked,
      api.home.current.first.items.single.track!.liked,
    ];
    const ids = ['ytmusic:a2', 'ytmusic:top', 'ytmusic:p1', 'ytmusic:r1'];
    expect(marks(), everyElement(isFalse));
    for (final id in ids) {
      expect(await c.like(commandId: 'l$id', trackId: id), isA<Ack>());
    }
    expect(marks(), everyElement(isTrue));
    expect(api.album('ytmusic:al').current!.tracks[0].liked, isFalse);
    expect(api.queue.current.entries, isEmpty);
    final artist = api.artist('ytmusic:UC').current;
    for (final id in ids.where((x) => x != 'ytmusic:top')) {
      await c.dislike(commandId: 'd$id', trackId: id);
    }
    expect(marks(), [false, true, false, false, false]);
    expect(identical(api.artist('ytmusic:UC').current, artist), isTrue);
  });

  test('a like shows on every upload of the recording', () async {
    port.uploads = {'ytmusic:a2', 'ytmusic:top'};
    final c = api.commands;
    await c.openAlbum(commandId: '1', albumId: 'ytmusic:al');
    await c.like(commandId: '2', trackId: 'ytmusic:a2');
    // Opened after the like, so its songs are new.
    await c.openArtist(commandId: '3', artistId: 'ytmusic:UC');
    await settle();
    List<bool> marks() => [
      api.album('ytmusic:al').current!.tracks[1].liked,
      api.artist('ytmusic:UC').current!.topTracks.single.liked,
    ];
    expect(marks(), [true, true]);
    expect(api.library.current.likedSongs.single.trackId, 'ytmusic:a2');
    // Taken back from the other one, and given there.
    await c.unlike(commandId: '4', trackId: 'ytmusic:top');
    expect(marks(), [false, false]);
    expect(api.library.current.likedSongs, isEmpty);
    await c.like(commandId: '5', trackId: 'ytmusic:top');
    expect(marks(), [true, true]);
    expect(api.library.current.likedSongs, hasLength(1));
  });

  test('an answer from before an unlike does not mark songs', () async {
    port.uploads = {'ytmusic:a2', 'ytmusic:top'};
    final c = api.commands;
    await c.like(commandId: '1', trackId: 'ytmusic:a2');
    final gate = port.likedDelay = Completer<void>();
    await c.openArtist(commandId: '2', artistId: 'ytmusic:UC');
    await settle();
    port.likedDelay = null;
    await c.unlike(commandId: '3', trackId: 'ytmusic:a2');
    gate.complete();
    await settle();
    expect(api.artist('ytmusic:UC').current!.topTracks.single.liked, isFalse);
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

  test('blocked songs are listed again after a restart', () async {
    // Audit M15: blocks used to live only in memory.
    port.blocks.add((trackId: 'ytmusic:x', blockId: 3, createdAt: 1700));
    final again = EngineAppApi(port, player: backend)..start();
    await settle();
    final list = (again.blocks.current as Supported).value;
    expect(list.single.target, 'ytmusic:x');
    expect(list.single.blockId, '3');
    expect(list.single.createdAt, 1700);
    // With its details, for the list of banned songs.
    final banned = again.bannedSongs.current.single;
    expect(banned.track.trackId, 'ytmusic:x');
    expect(banned.track.title, (await port.track('ytmusic:x')).title);
    expect((banned.blockId, banned.bannedAt), ('3', 1700));
    expect(
      await again.commands.unblock(commandId: '1', blockId: '3'),
      isA<Ack>(),
    );
    expect((again.blocks.current as Supported).value, isEmpty);
    expect(again.bannedSongs.current, isEmpty);
  });

  test('a banned song leaves Home at once and is first in the list', () async {
    port.blocks.add((trackId: 'ytmusic:old', blockId: 3, createdAt: 1700));
    final again = EngineAppApi(port, player: backend)..start();
    await settle();
    HomeDto home() => HomeDto(
      shelves: [
        for (final id in ['me:mix', 'me:recent', 'me:liked', 'ytmusic:top'])
          ShelfDto(
            id: id,
            title: id,
            items: [
              SearchItemDto.track(t('a')),
              if (id != 'ytmusic:top') SearchItemDto.track(t('b')),
            ],
          ),
      ],
      failures: const [],
    );
    Map<String, List<String>> rows() => {
      for (final s in again.home.current)
        s.shelfId: [for (final i in s.items) i.id],
    };
    again.applyHome(home());
    await again.commands.blockTrack(commandId: '1', trackId: 'ytmusic:a');
    expect(rows(), {
      'me:mix': ['ytmusic:b'],
      'me:recent': ['ytmusic:b'],
      'me:liked': ['ytmusic:a', 'ytmusic:b'],
    });
    expect(
      [for (final b in again.bannedSongs.current) b.track.trackId],
      ['ytmusic:a', 'ytmusic:old'],
    );

    again.applyHome(home());
    await again.commands.dislike(commandId: '2', trackId: 'ytmusic:a');
    expect(rows().keys, ['me:mix', 'me:recent', 'me:liked']);
    expect(rows()['me:mix'], ['ytmusic:b']);
    expect(rows()['me:recent'], ['ytmusic:a', 'ytmusic:b']);
    expect(again.bannedSongs.current, hasLength(2), reason: 'only bans');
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

  test('a slow album does not replace a song chosen after it', () async {
    final gate = port.albumDelay = Completer<void>();
    final old = api.commands.playCollection(
      commandId: '1',
      kind: 'album',
      id: 'ytmusic:al',
      startIndex: 0,
      shuffle: false,
    );
    await settle();
    await api.commands.play(commandId: '2', trackId: 'ytmusic:new');
    gate.complete();
    await old;
    expect(
      port.calls.where((c) => c.startsWith('playTracks')).last,
      'playTracks ytmusic:new 0',
    );
  });
  test('a late shuffle leaves a newer queue alone', () async {
    final gate = port.playDelay = Completer<void>();
    final old = api.commands.playCollection(
      commandId: '1',
      kind: 'album',
      id: 'ytmusic:al',
      startIndex: 0,
      shuffle: true,
    );
    await settle();
    port.playDelay = null;
    await api.commands.play(commandId: '2', trackId: 'ytmusic:new');
    gate.complete();
    await old;
    expect(port.calls.last, 'playTracks ytmusic:new 0');
  });
  test('an older home page does not replace a newer one', () async {
    final gate = port.homeDelay = Completer<HomeDto>();
    final old = api.commands.loadHome(commandId: '1');
    await settle();
    port.homeDelay = null;
    await api.commands.refreshHome(commandId: '2');
    expect(api.home.current, isNotEmpty);
    gate.complete(const HomeDto(shelves: [], failures: []));
    await old;
    expect(api.home.current, isNotEmpty);
  });
  test('the last of like and unlike is what stays', () async {
    final gate = port.likeDelay = Completer<void>();
    final old = api.commands.like(commandId: '1', trackId: 'ytmusic:z');
    await settle();
    await api.commands.unlike(commandId: '2', trackId: 'ytmusic:z');
    gate.complete();
    await old;
    expect(api.liked.contains('ytmusic:z'), isFalse);
    expect(port.calls.last, 'unlike ytmusic:z', reason: 'stored last too');
  });
  test('the volume shown is the one set last', () async {
    LimitedBackend(backend, volume);
    final gate = backend.delay = Completer<void>();
    final old = api.commands.setVolume(commandId: '1', volume: 80);
    await settle();
    backend.delay = null;
    final last = api.commands.setVolume(commandId: '2', volume: 8);
    expect(api.playback.current.volume, 8);
    gate.complete();
    await (old, last).wait;
    expect(api.playback.current.volume, 8);
    expect(backend.volume, 0.08);
  });

  /// Closes the app and starts it again; the player is as loud as can be until told.
  Future<(EngineAppApi, FakeBackend)> restart() async {
    final player = FakeBackend();
    final volume = MasterVolume();
    final limited = LimitedBackend(player, volume);
    final again = EngineAppApi(port, player: limited, volume: volume)..start();
    await limited.open('song');
    return (again, player);
  }

  for (final chosen in [0, 3, 65, 100]) {
    test('a volume of $chosen is kept when the app starts again', () async {
      await api.commands.setVolume(commandId: '1', volume: chosen);
      for (var i = 0; i < 2; i++) {
        final (again, player) = await restart();
        expect(again.playback.current.volume, chosen);
        expect(player.volume, chosen / 100);
      }
    });
  }

  test('a prompt during which the app closes does not change it', () async {
    await api.commands.setVolume(commandId: '1', volume: 40);
    await volume.setShare(Quieter.prompt, 0.3);
    expect(api.playback.current.volume, 40);
    final (again, player) = await restart();
    expect(again.playback.current.volume, 40);
    expect(player.volume, 0.4);
  });

  test('the first start is at full volume', () async {
    final (_, player) = await restart();
    expect(player.volume, 1);
  });

  for (final damage in ['["not settings', '[1]', '{"player.volume": "loud"}']) {
    test('a volume that cannot be read is a low one: $damage', () async {
      port.prefs = damage;
      final (again, player) = await restart();
      expect(again.playback.current.volume, EngineAppApi.carefulVolume);
      expect(player.volume, EngineAppApi.carefulVolume / 100);
    });
  }

  test('a volume that cannot be stored still counts now', () async {
    LimitedBackend(backend, volume);
    port.fail = blocked;
    final r = await api.commands.setVolume(commandId: '1', volume: 3);
    expect(r, isA<Ack>());
    expect(backend.volume, 0.03);
    expect(api.playback.current.volume, 3);
  });
  for (final after in ['pause', 'next', 'clear']) {
    test('a slow album is given up after $after', () async {
      final gate = port.albumDelay = Completer<void>();
      final old = api.commands.playCollection(
        commandId: '1',
        kind: 'album',
        id: 'ytmusic:al',
        startIndex: 0,
        shuffle: false,
      );
      await settle();
      await switch (after) {
        'pause' => api.commands.pause(commandId: '2'),
        'next' => api.commands.next(commandId: '2'),
        _ => api.commands.clearQueue(commandId: '2', expectedRevision: 1),
      };
      gate.complete();
      expect(await old, isA<Ack>());
      expect(port.calls.where((c) => c.startsWith('playTracks')), isEmpty);
    });
  }
  test('a home page that fails to load stops loading', () async {
    await api.commands.loadHome(commandId: '1');
    port.fail = blocked;
    expect(await api.commands.refreshHome(commandId: '2'), isA<Rejected>());
    expect(api.home.current, isNotEmpty);
    expect(api.home.current.any((s) => s.loading), isFalse);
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

  test('lyrics from before they were turned off and on are dropped', () async {
    LyricsDto words(String s) =>
        LyricsDto(plain: s, lines: [], sourceLabel: '', instrumental: false);
    for (final fails in [false, true]) {
      final id = 'ytmusic:$fails';
      final gate = port.lyricsGate = Completer<LyricsDto>();
      final read = api.lyrics(id);
      api.setLyrics(false);
      port.lyricsGate = null;
      port.lyricsReply = words('new');
      api.setLyrics(true);
      await settle();
      expect(read.current.plain, 'new');
      fails ? gate.completeError('late') : gate.complete(words('old'));
      await settle();
      expect(read.current.plain, 'new');
      // Nor does an old failure hold up or repeat the lookup.
      final asked = port.calls.where((c) => c == 'lyrics $id').length;
      api.lyrics(id);
      expect(port.calls.where((c) => c == 'lyrics $id').length, asked);
    }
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

  test('a failing lyrics lookup is not repeated on every read', () async {
    // Audit M17: screens rebuild often, and each rebuild reads the lyrics.
    port.fail = blocked;
    for (var i = 0; i < 100; i++) {
      api.lyrics('ytmusic:c');
      await settle();
    }
    expect(port.calls.where((c) => c == 'lyrics ytmusic:c'), hasLength(1));
  });

  test('a failed lyrics lookup is tried again after the wait', () async {
    api.lyricsRetryBase = Duration.zero;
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

  group('taste setup', () {
    late Commands c;
    List<String> grid() => [
      for (final a in api.taste.current.artists)
        '${a.artistId}${a.picked ? '*' : ''}',
    ];
    setUp(() {
      port.features = {'taste_setup', 'recommendations'};
      api.start();
      c = api.commands;
    });

    test('languages, then artists with photos, then similar ones', () async {
      expect(api.taste.current.status, TasteStatus.needed);
      await c.setTasteLanguages(commandId: '1', codes: ['ml']);
      expect(api.taste.current.languages.map((l) => l.picked), [true, false]);
      expect(await c.loadTasteArtists(commandId: '2'), isA<Ack>());
      await settle();
      expect(grid(), ['a', 'b']);
      expect(
        api.taste.current.artists.first.artwork,
        const UrlArt('https://photo.invalid/a'),
      );
      await c.setTasteArtist(commandId: '3', artistId: 'a', on: true);
      await settle();
      expect(grid(), ['a*', 'a-like', 'b']);
      await c.setTasteArtist(commandId: '4', artistId: 'a', on: false);
      expect(api.taste.current.pickedArtists, isEmpty);
      expect(
        await c.setTasteArtist(commandId: '5', artistId: 'zz', on: true),
        isA<Rejected>(),
      );
    });

    test('a searched artist stays in the grid afterwards', () async {
      await c.loadTasteArtists(commandId: '1');
      port.results = {
        SearchKindDto.artists: [
          page('ytmusic', [const SearchItemDto.artist(id: 'x', name: 'X')]),
        ],
      };
      await c.searchTasteArtists(commandId: '2', query: 'x');
      expect(grid(), ['x']);
      await c.setTasteArtist(commandId: '3', artistId: 'x', on: true);
      await c.searchTasteArtists(commandId: '4', query: '');
      await settle();
      expect(grid(), ['a', 'b', 'x*', 'x-like']);
    });

    test('says why artists are missing, and can still finish', () async {
      port.fail = blocked;
      expect(await c.loadTasteArtists(commandId: '1'), isA<Rejected>());
      expect(api.taste.current.error, ErrorCode.blocked_by_provider);
      expect(api.taste.current.loading, isFalse);
      port.fail = null;
      expect(await c.finishTasteSetup(commandId: '2'), isA<Ack>());
      expect(api.taste.current.status, TasteStatus.done);
      expect(api.home.current, isNotEmpty);
    });

    test('photos stop after repeated failures', () async {
      await c.loadTasteArtists(commandId: '1');
      port.fail = blocked;
      await settle();
      expect(grid(), ['a', 'b']);
    });

    test('the mix ratio is saved and home follows', () async {
      await c.setMixRatio(commandId: '1', familiarPercent: 40);
      expect(api.session.current.familiarPercent, 40);
      expect(port.savedTaste.familiarPercent, 40);
      expect(
        await c.setMixRatio(commandId: '2', familiarPercent: 101),
        isA<Rejected>(),
      );
    });

    test('a home row plays from the tapped song', () async {
      await c.loadHome(commandId: '1');
      await c.playCollection(
        commandId: '2',
        kind: 'homeShelf',
        id: 'me:recent',
        startIndex: 0,
        shuffle: false,
      );
      expect(port.calls.last, 'playTracks ytmusic:r1 0');
    });
  });

  group('moment mode', () {
    late Commands c;
    Moment m() => api.moment.current;
    setUp(() {
      port.features = {'moment_mode', 'dislikes'};
      api.start();
      c = api.commands;
    });

    test('starts from words, shows what it understood, and stops', () async {
      expect(m().status, MomentStatus.off);
      expect(m().examples, ['celebration']);
      await c.previewMoment(commandId: '1', text: 'chill rap');
      expect(m().preview, ['chill', 'rap']);

      port.momentGate = Completer();
      final reply = c.startMoment(commandId: '2', text: 'chill rap');
      expect(m().status, MomentStatus.starting);
      port.momentGate!.complete();
      expect(await reply, isA<Ack>());
      expect(m().status, MomentStatus.on);
      expect((m().text, m().loose), ('chill rap', true));
      expect(m().understood, ['chill', 'rap']);

      expect(await c.stopMoment(commandId: '3'), isA<Ack>());
      expect((m().status, m().text), (MomentStatus.off, null));
    });

    test('a failed start says why and changes nothing', () async {
      port.fail = blocked;
      expect(
        await c.startMoment(commandId: '1', text: 'party'),
        isA<Rejected>(),
      );
      expect(m().status, MomentStatus.off);
      expect(m().error, ErrorCode.blocked_by_provider);
    });

    test('follows picks the engine adds as songs are played', () async {
      await c.startMomentFromSongs(commandId: '1', trackIds: []);
      expect(m().status, MomentStatus.on);
      expect(m().picks, isEmpty);
      port.savedMoment = MomentDto(
        understood: const [],
        loose: false,
        picks: [t('a')],
      );
      port.events$.add(EngineEventDto.trackChanged(seq: BigInt.one));
      await settle();
      expect(m().picks.single.trackId, 'ytmusic:a');
    });

    test('a dislike in it is gone after it, and a like stays', () async {
      await c.like(commandId: '1', trackId: 'ytmusic:a');
      await c.startMoment(commandId: '2', text: 'party');
      await c.dislike(commandId: '3', trackId: 'ytmusic:a');
      expect(api.dislikedTracks.current, {'ytmusic:a'});
      expect(api.liked, contains('ytmusic:a'));
      await c.stopMoment(commandId: '4');
      expect(api.dislikedTracks.current, isEmpty);
    });
  });

  test('without moment mode in the build, it is unavailable', () async {
    port.features = {};
    api.start();
    expect(api.moment.current.status, MomentStatus.unavailable);
    final r = await api.commands.startMoment(commandId: '1', text: 'party');
    expect((r as Rejected).reason, ErrorCode.unsupported);
  });

  test('without the setup in the build, nothing is offered', () {
    port.features = {};
    port.savedTaste = const TasteDto(
      status: TasteStatusDto.needed,
      languages: [],
      artists: [],
      familiarPercent: 30,
    );
    api.start();
    expect(api.taste.current.status, TasteStatus.unavailable);
    expect(api.session.current.familiarPercent, 30);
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
        crashEntries: ({details = false}) async => const [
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

  test('the equalizer reaches the UI and takes its commands', () async {
    expect(api.playbackModes.current.effects['EQ'], isNull);
    api.setOutput((id: 'bluetooth:Buds', name: 'Buds', kind: 'bluetooth'));
    expect(port.calls, contains('eqSetOutput bluetooth:Buds'));
    port.eq$.add(
      EqDto(
        enabled: true,
        profile: 'Custom',
        presets: const ['Flat', 'Warm'],
        gains: Float64List.fromList([6, 0, 0, 0, 0, 0, 0, 0, 0, -2.5]),
        preampDb: -1,
        autoHeadroom: true,
        bypass: false,
        outputProfile: null,
        appliedPreampDb: -7.8,
        mayDistort: false,
        unsaved: true,
        response: const [EqPointDto(hz: 20, db: 3)],
      ),
    );
    await settle();
    final e = api.eq.current;
    expect((e.enabled, e.activeProfile, e.unsaved), (true, 'Custom', true));
    expect((e.bandGains.first, e.bandGains.last), (6.0, -2.5));
    expect((e.preampDb, e.appliedPreampDb), (-1.0, -7.8));
    expect(e.perOutputProfile, isEmpty);
    expect(e.response.single, (hz: 20.0, db: 3.0));
    expect(api.outputs.current.available.single.eqProfile, 'Custom');

    final c = api.commands;
    port.calls.clear();
    for (final reply in [
      await c.setEq(commandId: '1', enabled: false),
      await c.selectEqPreset(commandId: '2', name: 'Warm'),
      await c.setEqBand(commandId: '3', index: 2, gainDb: 1.5),
      await c.saveCustomEq(commandId: '4'),
      await c.setPreamp(commandId: '5', db: -3),
      await c.setAutoHeadroom(commandId: '6', on: false),
      await c.setEqBypass(commandId: '7', on: true),
      await c.assignEqToOutput(commandId: '8', outputId: 'x', profile: ''),
    ]) {
      expect(reply, isA<Ack>());
    }
    expect(port.calls, [
      'eqSetEnabled false',
      'eqSelect Warm',
      'eqSetBand 2 1.5',
      'eqSave',
      'eqSetPreamp -3.0',
      'eqSetAutoHeadroom false',
      'eqSetBypass true',
      'eqAssign x ',
    ]);
    expect(
      await c.setEqBand(commandId: '9', index: -1, gainDb: 0),
      isA<Rejected>(),
    );
  });

  test('without the equalizer in the build it stays unsupported', () {
    final off = FakePort()..features = {'lyrics'};
    final a = EngineAppApi(off, player: backend)..start();
    expect(a.playbackModes.current.effects['EQ'], 'unsupported');
    a.setOutput((id: 'x', name: 'x', kind: 'speaker'));
    expect(off.calls, isNot(contains('eqSetOutput x')));
  });

  test('the connected output and its tuning reach the UI', () async {
    api.setOutput((id: 'bluetooth:Buds', name: 'Buds', kind: 'bluetooth'));
    expect(port.calls, contains('tuningSetOutput bluetooth:Buds'));
    expect(api.outputs.current.selected, 'bluetooth:Buds');
    expect(api.outputs.current.available.single.name, 'Buds');

    port.tuning$.add(
      const TuningDto(
        mode: TuningModeDto.noiseCancelling,
        enabled: true,
        comparing: false,
        current: SavedTuningDto(
          estimate: false,
          device: 'Buds',
          target: 'Ref',
          mine: false,
          sources: ['x'],
          beforeDb: 3,
          afterDb: 1,
          bassLimited: false,
        ),
        savedModes: [TuningModeDto.noiseCancelling],
        test: TuningTestDto(
          round: 12,
          rounds: 13,
          focus: TuningFocusDto.finalCheck,
          sideB: true,
        ),
        hasTaste: true,
        speaker: false,
        hearing: HearingDto(
          saved: true,
          enabled: true,
          steps: 8,
          beep: 0,
          progress: 0,
          settingVolume: false,
          volumeChanged: false,
          rightEar: false,
          largeDifference: false,
          problem: HearingProblemDto.tooQuiet,
        ),
        loudness: LoudnessDto(
          on_: true,
          limitDb: 85,
          levelDb: 91,
          weekShare: 0.5,
          warning: LoudnessWarningDto.tooLoud,
        ),
      ),
    );
    await settle();
    final t = api.tuning.current;
    expect(t.mode, TuningMode.noiseCancelling);
    expect(t.current?.target, 'Ref');
    expect(t.test?.focus, TuningFocus.finalCheck);
    expect(t.test?.side, TuningSide.b);
    expect(t.hasTaste, isTrue);
    expect(api.hearing.current.problem, HearingProblem.tooQuiet);
    expect(api.loudness.current.levelDb, 91);
    expect(api.loudness.current.warning, LoudnessWarning.tooLoud);
  });

  test('a hearing check pauses the music and plays each beep', () async {
    final beeps = FakeBeeps();
    final api = EngineAppApi(port, player: backend, beeps: beeps);
    final c = api.commands;
    await c.startHearingCheck(commandId: '1');
    await c.answerHearingCheck(commandId: '2', heard: true);
    await c.replayHearingBeep(commandId: '3');
    await c.answerHearingCheck(commandId: '4', heard: false);
    // The check ended with the last answer: nothing more to play.
    expect(beeps.heard, [2, 1, 1]);
    expect(beeps.stops, 1);
    expect(backend.pauses, 1);
    expect(
      port.calls,
      containsAllInOrder([
        'hearingStart',
        'hearingAnswer true',
        'hearingAnswer false',
      ]),
    );
  });

  TuningDto checking(int? step, {bool volume = false, int beep = 1}) =>
      TuningDto(
        mode: TuningModeDto.normal,
        enabled: false,
        comparing: false,
        savedModes: const [],
        hasTaste: false,
        speaker: false,
        hearing: HearingDto(
          saved: false,
          enabled: false,
          step: step,
          steps: 8,
          beep: beep,
          progress: 0.02,
          settingVolume: volume,
          volumeChanged: false,
          rightEar: false,
          largeDifference: false,
        ),
        loudness: const LoudnessDto(on_: true, limitDb: 85, weekShare: 0),
      );

  test('says when a beep plays, and ends the check if none can', () async {
    final beeps = FakeBeeps();
    final api = EngineAppApi(port, player: backend, beeps: beeps);
    final c = api.commands;
    api.onTuning(checking(0, beep: 2));
    expect(api.hearing.current.beep, 2);
    expect(api.hearing.current.progress, 0.02);
    await c.startHearingCheck(commandId: '1');
    expect(api.hearing.current.playing, isTrue);
    await c.replayHearingBeep(commandId: '2');
    // The first one was cut off by the second, which still plays.
    beeps.done[0]();
    expect(api.hearing.current.playing, isTrue);
    beeps.done[1]();
    expect(api.hearing.current.playing, isFalse);

    beeps.broken = true;
    expect(await c.replayHearingBeep(commandId: '3'), isA<Rejected>());
    expect(api.hearing.current.playing, isFalse);
    expect(port.calls.last, 'hearingCancel');
    expect(beeps.stops, 1);
    await api.checkVolume.end();
  });

  test("music never comes back at the hearing check's volume", () async {
    final volume = MasterVolume();
    final phone = FakePhone();
    final log = <String>[];
    phone.onSet = (v) => log.add('phone $v');
    backend.onVolume = (v) => log.add('music $v');
    final api = EngineAppApi(
      port,
      player: LimitedBackend(backend, volume),
      volume: volume,
      beeps: FakeBeeps(),
      phoneVolume: phone,
    )..setOutput((id: 'buds', name: 'Buds', kind: 'bluetooth'));
    Future<void> look() async {
      await Future<void>.delayed(const Duration(milliseconds: 600));
    }

    api.onTuning(checking(0, volume: true));
    await api.commands.startHearingCheck(commandId: '1');
    expect(log, ['music 0.0']);
    expect(api.hearing.current.phoneVolume, 0.25);
    // Setting it is what the first step is for.
    phone.step = 10;
    await look();
    expect(api.hearing.current.phoneVolume, 0.5);
    expect(port.calls, isNot(contains('hearingVolumeChanged')));
    // After that it must stay.
    api.onTuning(checking(0));
    await look();
    expect(port.calls, isNot(contains('hearingVolumeChanged')));
    phone.step = 12;
    await look();
    expect(port.calls, contains('hearingVolumeChanged'));

    api.onTuning(checking(null));
    await settle();
    expect(log, ['music 0.0', 'phone 5', 'music 1.0']);
    expect(api.hearing.current.phoneVolume, isNull);

    // The headphones go during a check: theirs is put back when they return.
    log.clear();
    api.onTuning(checking(0, volume: true));
    await api.commands.startHearingCheck(commandId: '2');
    phone.step = 11;
    await look();
    // The phone switches, and is asked for its volume, before it announces it.
    phone
      ..output = 'speaker'
      ..step = 3;
    await look();
    api.setOutput((id: 'speaker', name: 'This device', kind: 'speaker'));
    api.onTuning(checking(null));
    await settle();
    expect(log, ['music 0.0', 'music 1.0']);
    phone
      ..output = 'buds'
      ..step = 11;
    api.setOutput((id: 'buds', name: 'Buds', kind: 'bluetooth'));
    await settle();
    expect(log.last, 'phone 5');
  });

  test('a volume turned down during a check is never turned up', () async {
    final phone = FakePhone();
    final check = CheckVolume(
      phone,
      mute: () async {},
      unmute: () async {},
      onRead: (_, {required moved}) {},
      onFailed: () {},
    );
    await check.begin();
    phone.step = 2;
    await check.end();
    expect(phone.step, 2);
    await check.begin();
    phone.output = 'speaker';
    await check.end();
    phone
      ..output = 'buds'
      ..step = 1;
    await check.outputChanged();
    expect(phone.step, 1);
  });

  test("an app closed during a check puts the volume back later", () async {
    final dir = Directory.systemTemp.createTempSync('check');
    addTearDown(() => dir.deleteSync(recursive: true));
    final phone = FakePhone();
    CheckVolume open() => CheckVolume(
      phone,
      file: File('${dir.path}/v.json'),
      mute: () async {},
      unmute: () async {},
      onRead: (_, {required moved}) {},
      onFailed: () {},
      every: const Duration(milliseconds: 5),
    );
    await open().begin();
    phone.step = 14;
    await Future<void>.delayed(const Duration(milliseconds: 50));
    phone.output = 'speaker';
    await open().outputChanged();
    expect(phone.step, 14);
    phone.output = 'buds';
    await open().outputChanged();
    expect(phone.step, 5);
    // Only once: a volume the listener picks later stays.
    phone.step = 14;
    await open().outputChanged();
    expect(phone.step, 14);
  });

  group('during a headphone test', () {
    late FakeBeeps beeps;
    late FakePhone phone;
    late FakeEvents events;
    late EngineAppApi api;
    final call = AudioInterruptionEvent(true, AudioInterruptionType.pause);
    final callEnds = AudioInterruptionEvent(false, AudioInterruptionType.pause);

    void playback(PlaybackStateDto state) => port.events$.add(
      EngineEventDto.playbackStateChanged(seq: BigInt.two, state: state),
    );
    TuningDto comparing(bool on) => TuningDto(
      mode: TuningModeDto.normal,
      enabled: false,
      comparing: false,
      savedModes: const [],
      hasTaste: false,
      speaker: false,
      test: on
          ? const TuningTestDto(
              round: 2,
              rounds: 16,
              focus: TuningFocusDto.bass,
              sideB: false,
            )
          : null,
      hearing: checking(null).hearing,
      loudness: checking(null).loudness,
    );

    setUp(() {
      beeps = FakeBeeps();
      phone = FakePhone();
      events = FakeEvents();
      api = EngineAppApi(
        port,
        player: backend,
        beeps: beeps,
        phoneVolume: phone,
      )..start();
      api.focus = AudioFocus(
        events,
        api.playback,
        api.commands,
        api.masterVolume,
        listenerPauses: api.listenerPauses.stream,
        onTest: api.onTest,
      );
      addTearDown(api.checkVolume.end);
    });

    Future<void> startCheck() async {
      expect(await api.commands.startHearingCheck(commandId: '1'), isA<Ack>());
      api.onTuning(checking(0, beep: 3));
      expect(beeps.done.length, 1);
      expect(events.tests.last, isTrue);
    }

    for (final (name, event) in [
      ('a call', call),
      ('an alarm', AudioInterruptionEvent(true, AudioInterruptionType.duck)),
      (
        'another player',
        AudioInterruptionEvent(true, AudioInterruptionType.unknown),
      ),
      ('unplugging', null),
    ]) {
      test('$name stops the beeps until the listener goes on', () async {
        await startCheck();
        event == null ? events.noisy.add(null) : events.inter.add(event);
        await settle();
        expect(api.testInterrupted.current, isTrue);
        expect(beeps.stops, 1);
        expect(api.hearing.current.playing, isFalse);
        // An answer to a beep that was cut off doesn't count.
        final reply = await api.commands.answerHearingCheck(
          commandId: '2',
          heard: false,
        );
        expect(reply, isA<Rejected>());
        expect(port.calls, isNot(contains(startsWith('hearingAnswer'))));
        // Nothing comes back by itself.
        events.inter.add(callEnds);
        await settle();
        expect(api.testInterrupted.current, isTrue);
        expect(beeps.done.length, 1);

        await api.commands.replayHearingBeep(commandId: '3');
        expect(api.testInterrupted.current, isFalse);
        expect(beeps.done.length, 2);
        expect(api.hearing.current.beep, 3);
        expect(port.calls, isNot(contains('hearingCancel')));
        expect(port.calls, isNot(contains('hearingVolumeChanged')));
      });
    }

    test('it neither starts nor goes on while a call lasts', () async {
      events.refuse = true;
      final no = await api.commands.startHearingCheck(commandId: '1');
      expect((no as Rejected).reason, ErrorCode.unavailable);
      expect(port.calls, isNot(contains('hearingStart')));
      events.refuse = false;
      await startCheck();
      events.inter.add(call);
      await settle();
      events.refuse = true;
      final wait = await api.commands.replayHearingBeep(commandId: '2');
      expect((wait as Rejected).reason, ErrorCode.unavailable);
      expect(api.testInterrupted.current, isTrue);
      expect(beeps.done.length, 1);
    });

    test('a volume changed during a call starts the check over', () async {
      await startCheck();
      events.inter.add(call);
      await settle();
      phone.step = 15;
      await Future<void>.delayed(const Duration(milliseconds: 600));
      expect(port.calls, contains('hearingVolumeChanged'));
      expect(beeps.done.length, 1, reason: 'silent until the listener goes on');
      port.calls.clear();
      phone.step = 16; // Just before going on.
      await api.commands.replayHearingBeep(commandId: '2');
      expect(port.calls, contains('hearingVolumeChanged'));
      expect(beeps.done.length, 2);
    });

    test('no beep on another output after an interruption', () async {
      await startCheck();
      events.noisy.add(null);
      await settle();
      phone.output = 'speaker';
      await api.commands.replayHearingBeep(commandId: '2');
      expect(beeps.done.length, 1);
      expect(port.calls, contains('hearingCancel'));
    });

    for (final (name, event) in [
      ('a call', call),
      ('an alarm', AudioInterruptionEvent(true, AudioInterruptionType.duck)),
    ]) {
      test('$name pauses the listening test at its question', () async {
        playback(PlaybackStateDto.playing);
        await settle();
        expect(events.tests, [false]);
        await api.commands.startTuningTest(commandId: '1');
        api.onTuning(comparing(true));
        expect(events.tests.last, isTrue);
        events.inter.add(event);
        await settle();
        expect(port.calls.last, 'pause');
        expect(api.masterVolume.level, 1, reason: 'paused, never lowered');
        playback(PlaybackStateDto.paused);
        events.inter.add(callEnds);
        await settle();
        expect(port.calls, isNot(contains('resume')));
        port.calls.clear();
        await api.commands.answerTuningTest(
          commandId: '2',
          answer: TuningAnswer.a,
        );
        await api.commands.playTuningTestSide(
          commandId: '3',
          side: TuningSide.b,
        );
        expect(port.calls, isEmpty);
        expect(api.tuning.current.test!.round, 2);

        // The listener presses play.
        events.refuse = true;
        final no = await api.commands.resume(commandId: 'x');
        expect((no as Rejected).reason, ErrorCode.unavailable);
        expect(port.calls, isEmpty);
        events.refuse = false;
        await api.commands.resume(commandId: 'y');
        expect(port.calls, ['resume']);
        playback(PlaybackStateDto.playing);
        await settle();
        expect(api.testInterrupted.current, isFalse);
        expect(events.tests.last, isTrue);
        await api.commands.answerTuningTest(
          commandId: '4',
          answer: TuningAnswer.a,
        );
        expect(port.calls, isNotEmpty);

        // Afterwards calls are treated as usual.
        api.onTuning(comparing(false));
        await settle();
        expect(events.tests.last, isFalse);
        events.inter.add(call);
        await settle();
        playback(PlaybackStateDto.paused);
        events.inter.add(callEnds);
        await settle();
        expect(port.calls.last, 'resume');
      });
    }
  });

  test('music that starts during a hearing check ends it', () async {
    final api = EngineAppApi(port, player: backend, beeps: FakeBeeps())
      ..start()
      ..setOutput((id: 'buds', name: 'Buds', kind: 'bluetooth'));
    await api.commands.startHearingCheck(commandId: '1');
    port.events$.add(
      EngineEventDto.playbackStateChanged(
        seq: BigInt.two,
        state: PlaybackStateDto.playing,
      ),
    );
    await settle();
    expect(port.calls, contains('hearingCancel'));
  });

  test('loudness reaches the engine and its warnings can be set', () async {
    api.onLoudness(10, -12);
    await api.commands.setLoudnessWarnings(
      commandId: '1',
      on: true,
      limitDb: 80,
    );
    await api.commands.dismissLoudnessWarning(commandId: '2');
    expect(
      port.calls,
      containsAllInOrder([
        'loudnessPlayed 10.0 -12.0',
        'loudnessSetWarnings true 80.0',
        'loudnessDismiss',
      ]),
    );
  });

  test('an empty headphone search guesses the connected device', () async {
    await api.commands.searchHeadphones(commandId: '1', query: ' ');
    expect(api.tuningChoices.current.guesses.single.name, 'Guess');
    expect(api.tuningChoices.current.results, isEmpty);
    await api.commands.searchHeadphones(commandId: '2', query: 'hd 600');
    expect(api.tuningChoices.current.results.single.name, 'hd 600');
    expect(api.tuningChoices.current.guesses, hasLength(1));
    expect(api.tuningChoices.current.loading, isFalse);
  });

  test('the player and the output list name the same device', () async {
    void expectOutput(String name) {
      expect(api.outputs.current.available.single.name, name);
      expect(api.playback.current.outputRouteName, name);
    }

    api.setOutput((id: 'bluetooth:Buds', name: 'Buds', kind: 'bluetooth'));
    expectOutput('Buds');
    // Later playback updates keep the name.
    await api.commands.setVolume(commandId: '1', volume: 40);
    expectOutput('Buds');
    api.setOutput((id: 'speaker', name: 'Phone speaker', kind: 'speaker'));
    expectOutput('Phone speaker');
    expect(port.calls, contains('tuningSetOutput bluetooth:Buds'));
  });

  test('a lookup for the previous device is dropped', () async {
    port.tuningGate = Completer();
    final slow = api.commands.searchHeadphones(commandId: '1', query: 'old');
    expect(api.tuningChoices.current.loading, isTrue);
    api.setOutput((id: 'speaker', name: 'This device', kind: 'speaker'));
    port.tuningGate!.complete();
    await slow;
    expect(api.tuningChoices.current.results, isEmpty);
    expect(api.tuningChoices.current.loading, isFalse);
  });

  test('tuning commands reach the engine and report failures', () async {
    final c = api.commands;
    await c.loadTuningSuggestions(commandId: '1', device: 'Buds');
    expect(api.tuningChoices.current.suggestions.single.bassLimited, isTrue);
    await c.applyTuning(commandId: '2', device: 'Buds', target: 'Ref');
    await c.setTuningMode(commandId: '3', mode: TuningMode.transparency);
    await c.playTuningTestSide(commandId: '4', side: TuningSide.b);
    await c.answerTuningTest(commandId: '5', answer: TuningAnswer.same);
    expect(
      port.calls,
      containsAllInOrder([
        'tuningSuggest Buds inEar',
        'tuningApply Buds Ref false',
        'tuningSetMode transparency',
        'tuningTestPlay true',
        'tuningTestAnswer same',
      ]),
    );
    port.fail = const BridgeError(
      kind: 'network',
      message: 'x',
      retryable: true,
    );
    final r = await c.searchHeadphones(commandId: '6', query: 'a');
    expect((r as Rejected).reason, ErrorCode.network);
    expect(api.tuningChoices.current.loading, isFalse);
  });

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

  test('lyrics can be turned off and on again', () async {
    port.lyricsReply = const LyricsDto(
      plain: 'la la',
      lines: [],
      sourceLabel: 'LRCLIB',
      instrumental: false,
    );
    final words = api.lyrics('ytmusic:a');
    await pumpEventQueue();
    expect(words.current.plain, 'la la');
    expect(api.features.current.single.on, isTrue);

    expect(
      await api.commands.setFeature(commandId: '1', id: 'lyrics', on: false),
      isA<Ack>(),
    );
    expect(port.lyricsOn, isFalse);
    expect(api.features.current.single.on, isFalse);
    expect(words.current.plain, isNull);

    await api.commands.setFeature(commandId: '2', id: 'lyrics', on: true);
    await pumpEventQueue();
    expect(words.current.plain, 'la la');
  });

  test('internal switches are not listed or changeable', () async {
    expect(api.features.current.map((f) => f.id), ['lyrics']);
    final r = await api.commands.setFeature(
      commandId: '1',
      id: 'downloads',
      on: false,
    );
    expect((r as Rejected).reason, ErrorCode.unsupported);
    final without = FakePort()..features = {};
    final bare = EngineAppApi(without, player: backend)..start();
    expect(bare.features.current, isEmpty);
  });

  group('data saver', () {
    late FakeConnection connection;
    DataSaver saver() => api.dataSaver.current;
    Future<void> choose(DataSaverMode mode) =>
        api.commands.setDataSaver(commandId: '1', mode: mode);
    setUp(() {
      port.features = {'data_saver'};
      api.start();
      connection = FakeConnection();
    });

    test('is off until chosen, then follows the connection', () async {
      final following = api.dataSaverControl.follow(connection);
      connection.now.complete(true);
      await following;
      expect(saver(), (
        available: true,
        mode: DataSaverMode.off,
        active: false,
        knowsConnection: true,
      ));
      await choose(DataSaverMode.mobileData);
      expect(saver().active, isTrue);
      connection.changes$.add(false);
      await pumpEventQueue();
      expect(saver().active, isFalse);
    });

    test('a slow first answer does not undo a newer change', () async {
      await choose(DataSaverMode.mobileData);
      final following = api.dataSaverControl.follow(connection);
      connection.changes$.add(true);
      await pumpEventQueue();
      connection.now.complete(false);
      await following;
      expect(port.mobile, isTrue);
      expect(saver().active, isTrue);
    });

    test('without connection news only "always" is worth offering', () async {
      expect(saver().knowsConnection, isFalse);
      final following = api.dataSaverControl.follow(connection);
      connection.now.completeError(StateError('no'));
      await following;
      expect(saver().knowsConnection, isFalse);
      await choose(DataSaverMode.always);
      expect(saver().active, isTrue);
    });

    test('Wi-Fi only downloads are a separate choice', () async {
      expect(api.downloadSettings.current.wifiOnly, isFalse);
      final r = await api.commands.setWifiOnly(commandId: '1', on: true);
      expect(r, isA<Ack>());
      expect(api.downloadSettings.current.wifiOnly, isTrue);
      expect(saver().mode, DataSaverMode.off);
    });

    test('a setting that could not be kept is reported', () async {
      port.fail = const BridgeError(
        kind: 'io',
        message: 'disk',
        retryable: false,
      );
      final r = await api.commands.setDataSaver(
        commandId: '1',
        mode: DataSaverMode.always,
      );
      expect((r as Rejected).reason, ErrorCode.internal);
      expect(saver().mode, DataSaverMode.off);
    });
  });

  test('without data saver in the build, it is unavailable', () async {
    expect(api.dataSaver.current.available, isFalse);
    final r = await api.commands.setDataSaver(
      commandId: '1',
      mode: DataSaverMode.always,
    );
    expect((r as Rejected).reason, ErrorCode.unsupported);
  });

  group('playlists and the queue menu', () {
    late Commands c;
    setUp(() async {
      port.features = {'playlists', 'dislikes'};
      port.dislikedIds.add('ytmusic:d');
      port.putList('library:0', revision: 3);
      api.start();
      await settle();
      c = api.commands;
    });
    List<String> titles() => [
      for (final p in api.library.current.playlists) p.title,
    ];

    test('a playlist is made, filled, deleted and brought back', () async {
      expect(titles(), ['Mine']);
      final made = await c.createPlaylist(commandId: '1', name: 'Road');
      final id = (made as Ack).createdId!;
      expect(titles(), ['Mine', 'Road']);
      await c.addToPlaylist(
        commandId: '2',
        id: id,
        trackIds: ['ytmusic:a', 'ytmusic:b'],
        expectedRevision: 0,
      );
      final open = api.playlist(id).current!;
      expect(open.entries.map((e) => e.entryId), ['10', '11']);
      expect((open.editable, open.revision, open.owner), (true, 1, 'you'));
      expect(open.totalDuration, 400000);
      await c.playCollection(
        commandId: '3',
        kind: 'playlist',
        id: id,
        startIndex: 1,
        shuffle: false,
      );
      expect(port.calls.last, contains('ytmusic:b'));

      final stale = await c.deletePlaylist(
        commandId: '4',
        id: id,
        expectedRevision: 0,
      );
      expect((stale as Rejected).reason, ErrorCode.stale_revision);
      expect(port.calls, isNot(contains('delete $id')));
      await c.deletePlaylist(commandId: '5', id: id, expectedRevision: 1);
      expect(titles(), ['Mine']);
      expect(api.playlist(id).current, isNull);
      final n = api.notices.current.single;
      expect(n.kind, 'undo');
      expect(n.relatedIds, [id]);
      expect(await c.undo(commandId: '6', noticeId: n.noticeId), isA<Ack>());
      expect(titles(), contains('Mine'));
      expect(api.playlist(id).current, isNotNull);
      expect(api.notices.current, isEmpty);
      final twice = await c.undo(commandId: '7', noticeId: n.noticeId);
      expect((twice as Rejected).reason, ErrorCode.not_found);
    });

    test('an online playlist is kept, and shown as not editable', () async {
      const id = 'ytmusic:PLx';
      await c.openPlaylist(commandId: '1', playlistId: id);
      expect(api.playlist(id).current!.editable, isFalse);
      await c.addPlaylistToLibrary(commandId: '2', playlistId: id);
      final kept = api.library.current.playlists.last;
      expect((kept.title, kept.editable), ('Online', false));
      expect(kept.entries.map((e) => e.entryId).toSet().length, 2);
      await c.removePlaylistFromLibrary(commandId: '3', playlistId: id);
      expect(titles(), ['Mine']);
    });

    test('the Offline Library can be queued but not edited', () async {
      final r = await c.renamePlaylist(
        commandId: '1',
        id: offlineLibraryId,
        name: 'x',
        expectedRevision: 0,
      );
      expect((r as Rejected).reason, ErrorCode.invalid);
      api.saved.add('ytmusic:s');
      await c.addCollectionToQueue(
        commandId: '2',
        kind: 'playlist',
        id: offlineLibraryId,
        afterEntryId: '4',
      );
      expect(port.calls.last, 'insertAfter 4 [ytmusic:s] 0');
    });

    test('a queue song stops, loops and takes music after it', () async {
      await c.insertAfter(
        commandId: '1',
        expectedRevision: 5,
        entryId: '10',
        trackIds: ['ytmusic:a'],
      );
      await c.addCollectionToQueue(
        commandId: '2',
        kind: 'album',
        id: 'ytmusic:al',
        afterEntryId: '10',
      );
      await c.addCollectionToQueue(
        commandId: '3',
        kind: 'playlist',
        id: 'library:0',
      );
      for (final kind in QueuePointKind.values) {
        await c.setQueuePoint(
          commandId: '4',
          expectedRevision: 5,
          point: (entryId: '10', kind: kind),
        );
      }
      await c.setQueuePoint(commandId: '5', expectedRevision: 5, point: null);
      final link = await c.linkPlaylist(
        commandId: '6',
        playlistId: 'library:0',
      );
      expect((link as Ack).createdId, '7');
      await c.moveLinkedPlaylist(
        commandId: '7',
        expectedRevision: 5,
        linkId: '7',
        toIndex: 1,
      );
      await c.unlinkPlaylist(commandId: '8', expectedRevision: 5, linkId: '7');
      expect(port.calls.skip(port.calls.length - 9), [
        'insertAfter 10 [ytmusic:a] 5',
        'addCollection ytmusic:al album:true 10',
        'addCollection library:0 album:false null',
        'point stop 10 5',
        'point loop 10 5',
        'point none 5',
        'link library:0',
        'moveLink 7 1 5',
        'unlink 7 5',
      ]);

      port.queue = QueueDto(
        revision: BigInt.from(6),
        entries: const [],
        shuffled: false,
        repeat: const RepeatDto.off(),
        end: const EndBehaviourDto.stop(),
        temporary: false,
        point: QueuePointDto.loopTo(BigInt.from(10)),
        linked: [
          LinkedPlaylistDto(
            linkId: BigInt.from(7),
            playlistId: 'library:0',
            title: 'Mine',
            trackCount: 2,
          ),
        ],
        groups: [
          QueueGroupDto(
            groupId: BigInt.from(9),
            name: 'Trip',
            entries: frb.Uint64List.fromList([11, 10]),
          ),
        ],
      );
      api.refreshQueue();
      final q = api.queue.current;
      expect(q.point, (entryId: '10', kind: QueuePointKind.loopTo));
      expect(q.linkedPlaylists.single.linkId, '7');
      expect(q.linkedPlaylists.single.title, 'Mine');
      expect(q.groups.single.groupId, '9');
      expect(q.groups.single.name, 'Trip');
      expect(q.groups.single.entryIds, ['11', '10']);
      port.queue = QueueDto(
        revision: BigInt.from(7),
        entries: const [],
        shuffled: false,
        repeat: const RepeatDto.off(),
        end: const EndBehaviourDto.stop(),
        temporary: false,
        point: QueuePointDto.loopGroup(BigInt.from(9)),
        linked: const [],
        groups: port.queue.groups,
      );
      api.refreshQueue();
      expect(api.queue.current.point, (
        entryId: '10',
        kind: QueuePointKind.loopGroup,
      ));
      await c.setQueuePoint(
        commandId: '9',
        expectedRevision: 7,
        point: (entryId: '11', kind: QueuePointKind.loopGroup),
      );
      expect(port.calls.last, 'point loopGroup 9 7');
      final none = await c.setQueuePoint(
        commandId: '10',
        expectedRevision: 7,
        point: (entryId: '12', kind: QueuePointKind.stopAfterGroup),
      );
      expect((none as Rejected).reason, ErrorCode.invalid);
    });

    test('several songs are moved, removed, grouped and kept', () async {
      const two = ['11', '10'];
      await c.moveEntries(
        commandId: '1',
        expectedRevision: 5,
        entryIds: two,
        toIndex: 3,
      );
      await c.removeEntries(commandId: '2', expectedRevision: 5, entryIds: two);
      await c.undoQueueEdit(commandId: '3', expectedRevision: 5);
      final made = await c.groupEntries(
        commandId: '4',
        expectedRevision: 5,
        entryIds: two,
      );
      expect((made as Ack).createdId, '9');
      await c.ungroup(commandId: '5', expectedRevision: 5, groupId: '9');
      await c.ungroup(
        commandId: '6',
        expectedRevision: 5,
        groupId: '9',
        entryIds: ['11'],
      );
      await c.movePlaylistEntries(
        commandId: '7',
        id: 'library:0',
        entryIds: ['4', '2'],
        toIndex: 1,
        expectedRevision: 0,
      );
      final list = await c.createPlaylist(
        commandId: '8',
        name: 'Picked',
        trackIds: ['ytmusic:a', 'ytmusic:b'],
      );
      expect((list as Ack).createdId, 'library:1');
      expect(port.calls.skip(port.calls.length - 8), [
        'moveSeveral [11, 10] 3 5',
        'removeSeveral [11, 10] 5',
        'undoEdit 5',
        'group [11, 10] none 5',
        'ungroup 9 null 5',
        'ungroup 9 [11] 5',
        'moveSeveralIn library:0 [4, 2] 1 0',
        'create Picked [ytmusic:a, ytmusic:b]',
      ]);
      await c.groupEntries(
        commandId: '10',
        expectedRevision: 5,
        entryIds: two,
        point: QueuePointKind.loopGroup,
      );
      await c.renameGroup(
        commandId: '11',
        expectedRevision: 5,
        groupId: '9',
        name: 'Trip',
      );
      await c.shuffleEntries(
        commandId: '12',
        expectedRevision: 5,
        entryIds: two,
      );
      expect(port.calls.skip(port.calls.length - 3), [
        'group [11, 10] loop 5',
        'nameGroup 9 Trip 5',
        'mix [11, 10] 5',
      ]);
      final bad = await c.groupEntries(
        commandId: '9',
        expectedRevision: 5,
        entryIds: ['x', '1'],
      );
      expect((bad as Rejected).reason, ErrorCode.invalid);
    });

    test('a playlist has groups, which play as groups', () async {
      port.listGroups = [
        PlaylistGroupDto(
          groupId: BigInt.from(3),
          name: 'Duo',
          entries: frb.Int64List.fromList([10, 11]),
        ),
      ];
      const id = 'library:0';
      await c.addToPlaylist(
        commandId: '1',
        id: id,
        trackIds: ['ytmusic:a', 'ytmusic:b'],
        expectedRevision: 0,
      );
      final group = api.playlist(id).current!.groups.single;
      expect((group.groupId, group.name), ('3', 'Duo'));
      expect(group.entryIds, ['10', '11']);

      final from = port.calls.length;
      await c.shufflePlaylistEntries(
        commandId: '2',
        id: id,
        entryIds: ['10', '11'],
        expectedRevision: 1,
      );
      final made = await c.groupPlaylistEntries(
        commandId: '3',
        id: id,
        entryIds: ['10', '11'],
        expectedRevision: 1,
      );
      expect((made as Ack).createdId, '3');
      await c.ungroupPlaylistEntries(
        commandId: '4',
        id: id,
        groupId: '3',
        expectedRevision: 1,
      );
      await c.renamePlaylistGroup(
        commandId: '5',
        id: id,
        groupId: '3',
        name: 'Trip',
        expectedRevision: 1,
      );
      await c.undoPlaylistEdit(commandId: '6', id: id, expectedRevision: 1);
      expect(port.calls.skip(from), [
        'mixIn library:0 [10, 11] 1',
        'groupIn library:0 [10, 11] 1',
        'ungroupIn library:0 3 null 1',
        'nameGroupIn library:0 3 Trip 1',
        'undoIn library:0 1',
      ]);
      await c.playCollection(
        commandId: '7',
        kind: 'playlist',
        id: id,
        startIndex: 0,
        shuffle: true,
      );
      final like = port.calls.indexOf('groupLike library:0');
      expect(like, greaterThan(from));
      expect(port.calls.indexOf('shuffle true'), greaterThan(like));
    });

    test('a dislike takes back a like, and a like a dislike', () async {
      expect(api.dislikedTracks.current, {'ytmusic:d'});
      await c.like(commandId: '1', trackId: 'ytmusic:a');
      await c.dislike(commandId: '2', trackId: 'ytmusic:a');
      expect(api.dislikedTracks.current, {'ytmusic:d', 'ytmusic:a'});
      expect(api.library.current.likedSongs, isEmpty);
      await c.like(commandId: '3', trackId: 'ytmusic:a');
      await c.undislike(commandId: '4', trackId: 'ytmusic:d');
      expect(api.dislikedTracks.current, isEmpty);
    });
  });

  test('features not built yet say so', () async {
    final r = await api.commands.stopIntervals(commandId: '1');
    expect((r as Rejected).reason, ErrorCode.unsupported);
    expect(api.pulse.current, isA<Unsupported<Pulse>>());
    expect(api.home.current, isEmpty);
  });
}

extension on SearchGroup {
  String trackId() => primary.trackId;
}
