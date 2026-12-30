import 'dart:typed_data' show Uint8List;

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart'
    show Int64List, Uint64List;

import '../src/rust/api/browse.dart' as rust_browse;
import '../src/rust/api/browse.dart'
    show AlbumDto, ArtistDto, HomeDto, PlaylistDto;
import '../src/rust/api/commands.dart' as rust;
import '../src/rust/api/commands.dart'
    show EndBehaviourDto, RepeatDto, SearchKindDto, SourceResultsDto;
import '../src/rust/api/dto.dart';
import '../src/rust/api/engine.dart' as rust_engine;
import '../src/rust/api/info.dart' as rust_info;
import '../src/rust/api/info.dart' show CreditsDto, LyricsDto;
import '../src/rust/api/local.dart' as rust_local;
import '../src/rust/api/local.dart' show LocalFolderDto;
import '../src/rust/api/equalizer.dart' as rust_eq;
import '../src/rust/api/equalizer.dart' show EqDto;
import '../src/rust/api/data_saver.dart' as rust_saver;
import '../src/rust/api/data_saver.dart' show DataSaverDto, DataSaverModeDto;
import '../src/rust/api/moment.dart' as rust_moment;
import '../src/rust/api/moment.dart' show MomentDto;
import '../src/rust/api/playlists.dart' as rust_playlists;
import '../src/rust/api/playlists.dart'
    show GroupPointDto, LibraryPlaylistDto, QueuePointDto;
import '../src/rust/api/taste.dart' as rust_taste;
import '../src/rust/api/taste.dart';
import '../src/rust/api/tuning.dart' as rust_tuning;
import '../src/rust/api/tuning.dart';

export '../src/rust/api/browse.dart'
    show
        AlbumDto,
        AlbumSummaryDto,
        ArtistDto,
        HomeDto,
        PlaylistDto,
        ShelfDto,
        SourceFailureDto;
export '../src/rust/api/commands.dart'
    show
        EndBehaviourDto,
        EndBehaviourDto_Fallback,
        EndBehaviourDto_Radio,
        EndBehaviourDto_Stop,
        RepeatDto,
        RepeatDto_All,
        RepeatDto_Count,
        RepeatDto_Off,
        RepeatDto_One,
        SearchItemDto,
        SearchItemDto_Album,
        SearchItemDto_Artist,
        SearchItemDto_Playlist,
        SearchItemDto_Track,
        SearchKindDto,
        SourceResultsDto;
export '../src/rust/api/dto.dart';
export '../src/rust/api/equalizer.dart' show EqDto, EqPointDto;
export '../src/rust/api/info.dart' show CreditsDto, LyricLineDto, LyricsDto;
export '../src/rust/api/local.dart' show LocalFolderDto;
export '../src/rust/api/data_saver.dart' show DataSaverDto, DataSaverModeDto;
export '../src/rust/api/moment.dart' show MomentDto;
export '../src/rust/api/playlists.dart'
    show
        LibraryEntryDto,
        LibraryPlaylistDto,
        LinkedPlaylistDto,
        GroupPointDto,
        PlaylistGroupDto,
        QueueGroupDto,
        QueuePointDto,
        QueuePointDto_LoopGroup,
        QueuePointDto_LoopTo,
        QueuePointDto_StopAfterGroup,
        QueuePointDto_StopAfter;
export '../src/rust/api/taste.dart'
    show TasteArtistDto, TasteDto, TasteLanguageDto, TasteStatusDto;
export '../src/rust/api/tuning.dart'
    show
        HeadphoneDto,
        HeadphoneFormDto,
        HeadphoneSuggestionDto,
        HearingDto,
        HearingProblemDto,
        LoudnessDto,
        LoudnessWarningDto,
        SavedTuningDto,
        TuningAnswerDto,
        TuningDto,
        TuningFocusDto,
        TuningModeDto,
        TuningTestDto;

/// Everything [EngineAppApi] needs from the Rust engine. The production
/// implementation is [FrbEnginePort]; tests use a fake, so the adapter's logic
/// runs without the native library.
///
/// Calls throw [BridgeError] on failure.
abstract interface class EnginePort {
  /// IDs of the features in this build (`crates/core/src/feature.rs`).
  Set<String> enabledFeatures();
  bool lyricsEnabled();
  void setLyricsEnabled(bool on);

  Stream<EngineEventDto> events();
  QueueDto queueSnapshot();

  /// Where the current song is, or where Play will start it, in milliseconds.
  int playbackPosition();

  /// Keeps the queue and the place in the song, in case the app is closed now.
  void saveSession();

  Future<List<SourceResultsDto>> search(
    String text,
    SearchKindDto kind, {
    String? source,
    String? continuation,
  });
  Future<TrackDto> track(String id);
  Future<AlbumDto> album(String id);
  Future<ArtistDto> artist(String id);
  Future<PlaylistDto> playlist(String id);
  Future<HomeDto> home();

  List<TasteLanguageDto> tasteLanguages();
  TasteDto taste();
  void setTasteLanguages(List<String> codes);
  void setTasteArtist(TasteArtistDto artist, bool on);
  void endTasteSetup({required bool skipped});
  void setFamiliarPercent(int percent);
  Future<List<TasteArtistDto>> suggestedArtists();
  Future<List<TasteArtistDto>> similarArtists(String id);
  Future<TasteArtistDto> artistPhoto(String id);

  MomentDto? moment();
  List<String> understandMoment(String text);
  List<String> momentExamples();
  Future<void> startMomentFromWords(String text);
  Future<void> startMomentFromSongs(List<String> ids);
  void stopMoment();

  DataSaverDto dataSaver();
  Future<void> setDataSaver(DataSaverModeDto mode);
  Future<void> setWifiOnlySaves(bool on);
  Future<void> setOnMobileData(bool on);

  Future<void> playTracks(List<String> ids, int start);
  Future<void> playEntry(BigInt entryId);
  void pause();
  void resume();
  void seek(int positionMs);
  Future<void> next();
  Future<void> previous();
  Future<void> saveTrack(String id);
  List<String> savedTrackIds();
  String? libraryProblem();
  Future<void> clearCache();

  Future<BigInt> queuePlayNext(String trackId, int expectedRevision);
  Future<List<BigInt>> queueAdd(List<String> trackIds, int expectedRevision);
  void queueRemove(BigInt entryId, int expectedRevision);
  void queueMove(BigInt entryId, int to, int expectedRevision);
  void queueMoveEntries(List<BigInt> entries, int to, int expectedRevision);
  void queueRemoveEntries(List<BigInt> entries, int expectedRevision);
  void queueUndoEdit(int expectedRevision);
  void queueShuffleEntries(List<BigInt> entries, int expectedRevision);
  BigInt queueGroup(
    List<BigInt> entries,
    GroupPointDto point,
    int expectedRevision,
  );
  void queueRenameGroup(BigInt groupId, String name, int expectedRevision);
  void queueUngroup(
    BigInt groupId,
    List<BigInt>? entries,
    int expectedRevision,
  );
  void queuePin(BigInt entryId, bool pinned, int expectedRevision);
  void queueClear(int expectedRevision);
  void queueSetRepeat(RepeatDto mode, int expectedRevision);
  void queueSetShuffle(bool on, int expectedRevision);
  void queueSetEndBehaviour(EndBehaviourDto end, int expectedRevision);

  Future<void> queueInsertAfter(
    BigInt entryId,
    List<String> trackIds,
    int expectedRevision,
  );

  /// Adds a whole album or playlist after an entry, or after what the listener queued.
  Future<void> queueAddCollection(
    String id, {
    required bool isAlbum,
    BigInt? after,
  });
  void queueSetPoint(QueuePointDto? point, int expectedRevision);
  Future<BigInt> linkPlaylist(String id);
  void unlinkPlaylist(BigInt linkId, int expectedRevision);
  void moveLinkedPlaylist(BigInt linkId, int to, int expectedRevision);

  /// The listener's own playlists, then the online ones they keep.
  Future<List<LibraryPlaylistDto>> libraryPlaylists();
  Future<String> createPlaylist(String name, List<String> trackIds);
  void renamePlaylist(String id, String name);
  void setPlaylistDescription(String id, String text);
  void deletePlaylist(String id);
  void undoDeletePlaylist(String id);
  Future<void> addToPlaylist(
    String id,
    List<String> trackIds,
    int expectedRevision,
  );
  void removeFromPlaylist(String id, List<int> entryIds, int expectedRevision);
  void movePlaylistEntry(String id, int entryId, int to, int expectedRevision);
  void movePlaylistEntries(
    String id,
    List<int> entryIds,
    int to,
    int expectedRevision,
  );
  void shufflePlaylistEntries(String id, List<int> entryIds, int revision);
  BigInt groupPlaylistEntries(String id, List<int> entryIds, int revision);
  void ungroupPlaylistEntries(
    String id,
    BigInt groupId,
    List<int>? entryIds,
    int revision,
  );
  void renamePlaylistGroup(
    String id,
    BigInt groupId,
    String name,
    int revision,
  );
  void undoPlaylistEdit(String id, int revision);

  /// After playing a playlist: its groups are in the queue too.
  void queueGroupLikePlaylist(String id);
  Future<String> duplicatePlaylist(String id);
  Future<void> followPlaylist(String id);
  void unfollowPlaylist(String id);

  Future<void> dislike(String trackId);
  void undislike(String trackId);
  List<String> dislikedTrackIds();

  Future<void> like(String trackId);
  Future<void> unlike(String trackId);

  /// Those of [trackIds] to show as liked: a like counts for every upload of the
  /// same recording.
  Future<List<String>> likedAmong(List<String> trackIds);
  List<String> likedTrackIds();
  int blockTrack(String trackId);
  void unblock(int blockId);

  /// The blocked songs kept in the library, oldest first.
  List<({String trackId, int blockId, int createdAt})> trackBlocks();

  String uiPrefsJson();
  void setUiPref(String key, String? valueJson);

  /// The music folders now and after every change (scan progress included).
  Stream<List<LocalFolderDto>> localFolderEvents();
  List<TrackDto> localTracks();

  /// Adds a folder by path (from the shell's picker) and returns its ID.
  Future<String> addLocalFolder(String path);
  Future<void> removeLocalFolder(String folderId);
  Future<void> rescanLocalFolder(String folderId);

  /// A song's lyrics: stored, or looked up in the background and then stored.
  Future<LyricsDto> lyrics(String trackId);

  /// Who sang, wrote and produced a song: stored, or looked up and then stored.
  Future<CreditsDto> songCredits(String trackId);

  /// The current output's tuning now and after every change.
  Stream<TuningDto> tuningEvents();
  void tuningSetOutput(String id, String name, String kind);
  Future<List<HeadphoneDto>> tuningSearch(String query);
  Future<List<HeadphoneDto>> tuningGuess();
  Future<List<HeadphoneSuggestionDto>> tuningSuggest(
    String? device,
    HeadphoneFormDto form,
  );
  Future<void> tuningApply(String? device, String? target, bool mine);
  void tuningSetEnabled(bool on);
  void tuningSetMode(TuningModeDto mode);
  void tuningCompare(bool original);
  void tuningRemove();
  void tuningSetSpeaker(bool speaker);
  Future<void> tuningTestStart();
  void tuningTestPlay(bool sideB);
  Future<void> tuningTestAnswer(TuningAnswerDto answer);
  void tuningTestUndo();
  void tuningTestCancel();
  void hearingStart();

  /// The current question's sound as a WAV file, or null when no check runs.
  Uint8List? hearingBeep();
  void hearingAnswer(bool heard);
  void hearingVolumeChanged();
  void hearingCancel();
  void hearingSetEnabled(bool on);
  void hearingRemove();

  /// Music played for the last [secs] this far below full volume; null: nothing did.
  void loudnessPlayed(double secs, double? volumeDb);
  void loudnessSetWarnings(bool on, double limitDb);
  void loudnessDismiss();

  /// The equalizer now and after every change; empty when this build has none.
  Stream<EqDto> eqEvents();
  void eqSetOutput(String id);
  void eqSetEnabled(bool on);
  void eqSelect(String name);
  void eqSetBand(int index, double gainDb);
  void eqSave();
  void eqSetPreamp(double db);
  void eqSetAutoHeadroom(bool on);
  void eqSetBypass(bool on);
  void eqAssign(String outputId, String profile);
}

class FrbEnginePort implements EnginePort {
  const FrbEnginePort();

  static BigInt _b(int v) => BigInt.from(v);
  static Uint64List _u64s(List<BigInt> v) =>
      Uint64List.fromList([for (final x in v) x.toInt()]);

  @override
  Set<String> enabledFeatures() => rust_engine.enabledFeatures().toSet();
  @override
  bool lyricsEnabled() => rust_info.lyricsEnabled();
  @override
  void setLyricsEnabled(bool on) => rust_info.setLyricsEnabled(on_: on);

  @override
  Stream<EngineEventDto> events() => rust_engine.engineEvents();
  @override
  QueueDto queueSnapshot() => rust_engine.queueSnapshot();
  @override
  int playbackPosition() => rust_engine.playbackPosition().toInt();
  @override
  void saveSession() => rust_engine.saveSession();

  @override
  Future<List<SourceResultsDto>> search(
    String text,
    SearchKindDto kind, {
    String? source,
    String? continuation,
  }) => rust.search(
    text: text,
    kind: kind,
    source: source,
    continuation: continuation,
  );
  @override
  Future<TrackDto> track(String id) => rust.track(id: id);
  @override
  Future<AlbumDto> album(String id) => rust_browse.album(id: id);
  @override
  Future<ArtistDto> artist(String id) => rust_browse.artist(id: id);
  @override
  Future<PlaylistDto> playlist(String id) => rust_browse.playlist(id: id);
  @override
  Future<HomeDto> home() => rust_browse.home();

  @override
  List<TasteLanguageDto> tasteLanguages() => rust_taste.tasteLanguages();
  @override
  TasteDto taste() => rust_taste.taste();
  @override
  void setTasteLanguages(List<String> codes) =>
      rust_taste.setTasteLanguages(codes: codes);
  @override
  void setTasteArtist(TasteArtistDto artist, bool on) =>
      rust_taste.setTasteArtist(artist: artist, on_: on);
  @override
  void endTasteSetup({required bool skipped}) =>
      rust_taste.endTasteSetup(skipped: skipped);
  @override
  void setFamiliarPercent(int percent) =>
      rust_taste.setFamiliarPercent(percent: percent);
  @override
  Future<List<TasteArtistDto>> suggestedArtists() =>
      rust_taste.suggestedArtists();
  @override
  Future<List<TasteArtistDto>> similarArtists(String id) =>
      rust_taste.similarArtists(id: id);
  @override
  Future<TasteArtistDto> artistPhoto(String id) =>
      rust_taste.artistPhoto(id: id);

  @override
  MomentDto? moment() => rust_moment.moment();
  @override
  List<String> understandMoment(String text) =>
      rust_moment.understandMoment(text: text);
  @override
  List<String> momentExamples() => rust_moment.momentExamples();
  @override
  Future<void> startMomentFromWords(String text) =>
      rust_moment.startMomentFromWords(text: text);
  @override
  Future<void> startMomentFromSongs(List<String> ids) =>
      rust_moment.startMomentFromSongs(trackIds: ids);
  @override
  void stopMoment() => rust_moment.stopMoment();

  @override
  DataSaverDto dataSaver() => rust_saver.dataSaver();
  @override
  Future<void> setDataSaver(DataSaverModeDto mode) =>
      rust_saver.setDataSaver(mode: mode);
  @override
  Future<void> setWifiOnlySaves(bool on) =>
      rust_saver.setWifiOnlySaves(on_: on);
  @override
  Future<void> setOnMobileData(bool on) => rust_saver.setOnMobileData(on_: on);

  @override
  Future<void> playTracks(List<String> ids, int start) =>
      rust.playTracks(trackIds: ids, start: start);
  @override
  Future<void> playEntry(BigInt entryId) => rust.playEntry(entryId: entryId);
  @override
  void pause() => rust.pause();
  @override
  void resume() => rust.resume();
  @override
  void seek(int positionMs) => rust.seek(positionMs: _b(positionMs));
  @override
  Future<void> next() => rust.next();
  @override
  Future<void> previous() => rust.previous();
  @override
  Future<void> saveTrack(String id) => rust.saveTrack(id: id);
  @override
  List<String> savedTrackIds() => rust.savedTrackIds();
  @override
  String? libraryProblem() => rust.libraryProblem();
  @override
  Future<void> clearCache() => rust.clearCache();

  @override
  Future<BigInt> queuePlayNext(String trackId, int expectedRevision) => rust
      .queuePlayNext(trackId: trackId, expectedRevision: _b(expectedRevision));
  @override
  Future<List<BigInt>> queueAdd(
    List<String> trackIds,
    int expectedRevision,
  ) async {
    final ids = await rust.queueAdd(
      trackIds: trackIds,
      expectedRevision: _b(expectedRevision),
    );
    // FRB's 64-bit list yields ints or BigInts depending on platform.
    return [for (final i in ids) BigInt.parse('$i')];
  }

  @override
  void queueRemove(BigInt entryId, int expectedRevision) => rust.queueRemove(
    entryId: entryId,
    expectedRevision: _b(expectedRevision),
  );
  @override
  void queueMove(BigInt entryId, int to, int expectedRevision) =>
      rust.queueMove(
        entryId: entryId,
        to: to,
        expectedRevision: _b(expectedRevision),
      );
  @override
  void queueMoveEntries(List<BigInt> entries, int to, int expectedRevision) =>
      rust_playlists.queueMoveEntries(
        entries: _u64s(entries),
        to: to,
        expectedRevision: _b(expectedRevision),
      );
  @override
  void queueRemoveEntries(List<BigInt> entries, int expectedRevision) =>
      rust_playlists.queueRemoveEntries(
        entries: _u64s(entries),
        expectedRevision: _b(expectedRevision),
      );
  @override
  void queueUndoEdit(int expectedRevision) =>
      rust_playlists.queueUndoEdit(expectedRevision: _b(expectedRevision));
  @override
  void queueShuffleEntries(List<BigInt> entries, int expectedRevision) =>
      rust_playlists.queueShuffleEntries(
        entries: _u64s(entries),
        expectedRevision: _b(expectedRevision),
      );
  @override
  BigInt queueGroup(
    List<BigInt> entries,
    GroupPointDto point,
    int expectedRevision,
  ) => rust_playlists.queueGroup(
    entries: _u64s(entries),
    point: point,
    expectedRevision: _b(expectedRevision),
  );
  @override
  void queueRenameGroup(BigInt groupId, String name, int expectedRevision) =>
      rust_playlists.queueRenameGroup(
        groupId: groupId,
        name: name,
        expectedRevision: _b(expectedRevision),
      );
  @override
  void queueUngroup(
    BigInt groupId,
    List<BigInt>? entries,
    int expectedRevision,
  ) => rust_playlists.queueUngroup(
    groupId: groupId,
    entries: entries == null ? null : _u64s(entries),
    expectedRevision: _b(expectedRevision),
  );
  @override
  void queuePin(BigInt entryId, bool pinned, int expectedRevision) =>
      rust.queuePin(
        entryId: entryId,
        pinned: pinned,
        expectedRevision: _b(expectedRevision),
      );
  @override
  void queueClear(int expectedRevision) =>
      rust.queueClear(expectedRevision: _b(expectedRevision));
  @override
  void queueSetRepeat(RepeatDto mode, int expectedRevision) =>
      rust.queueSetRepeat(mode: mode, expectedRevision: _b(expectedRevision));
  @override
  void queueSetShuffle(bool on, int expectedRevision) =>
      rust.queueSetShuffle(on_: on, expectedRevision: _b(expectedRevision));
  @override
  void queueSetEndBehaviour(EndBehaviourDto end, int expectedRevision) => rust
      .queueSetEndBehaviour(end: end, expectedRevision: _b(expectedRevision));

  @override
  Future<void> queueInsertAfter(
    BigInt entryId,
    List<String> trackIds,
    int expectedRevision,
  ) => rust_playlists.queueInsertAfter(
    entryId: entryId,
    trackIds: trackIds,
    expectedRevision: _b(expectedRevision),
  );
  @override
  Future<void> queueAddCollection(
    String id, {
    required bool isAlbum,
    BigInt? after,
  }) =>
      rust_playlists.queueAddCollection(id: id, isAlbum: isAlbum, after: after);
  @override
  void queueSetPoint(QueuePointDto? point, int expectedRevision) =>
      rust_playlists.queueSetPoint(
        point: point,
        expectedRevision: _b(expectedRevision),
      );
  @override
  Future<BigInt> linkPlaylist(String id) => rust_playlists.linkPlaylist(id: id);
  @override
  void unlinkPlaylist(BigInt linkId, int expectedRevision) => rust_playlists
      .unlinkPlaylist(linkId: linkId, expectedRevision: _b(expectedRevision));
  @override
  void moveLinkedPlaylist(BigInt linkId, int to, int expectedRevision) =>
      rust_playlists.moveLinkedPlaylist(
        linkId: linkId,
        to: to,
        expectedRevision: _b(expectedRevision),
      );

  @override
  Future<List<LibraryPlaylistDto>> libraryPlaylists() =>
      rust_playlists.libraryPlaylists();
  @override
  Future<String> createPlaylist(String name, List<String> trackIds) =>
      rust_playlists.createPlaylist(name: name, trackIds: trackIds);
  @override
  void renamePlaylist(String id, String name) =>
      rust_playlists.renamePlaylist(id: id, name: name);
  @override
  void setPlaylistDescription(String id, String text) =>
      rust_playlists.setPlaylistDescription(id: id, text: text);
  @override
  void deletePlaylist(String id) => rust_playlists.deletePlaylist(id: id);
  @override
  void undoDeletePlaylist(String id) =>
      rust_playlists.undoDeletePlaylist(id: id);
  @override
  Future<void> addToPlaylist(
    String id,
    List<String> trackIds,
    int expectedRevision,
  ) => rust_playlists.addToPlaylist(
    id: id,
    trackIds: trackIds,
    expectedRevision: _b(expectedRevision),
  );
  @override
  void removeFromPlaylist(
    String id,
    List<int> entryIds,
    int expectedRevision,
  ) => rust_playlists.removeFromPlaylist(
    id: id,
    entryIds: Int64List.fromList(entryIds),
    expectedRevision: _b(expectedRevision),
  );
  @override
  void movePlaylistEntry(
    String id,
    int entryId,
    int to,
    int expectedRevision,
  ) => rust_playlists.movePlaylistEntry(
    id: id,
    entryId: entryId,
    to: to,
    expectedRevision: _b(expectedRevision),
  );
  @override
  void movePlaylistEntries(
    String id,
    List<int> entryIds,
    int to,
    int expectedRevision,
  ) => rust_playlists.movePlaylistEntries(
    id: id,
    entryIds: Int64List.fromList(entryIds),
    to: to,
    expectedRevision: _b(expectedRevision),
  );
  @override
  void shufflePlaylistEntries(String id, List<int> entryIds, int revision) =>
      rust_playlists.shufflePlaylistEntries(
        id: id,
        entryIds: Int64List.fromList(entryIds),
        expectedRevision: _b(revision),
      );
  @override
  BigInt groupPlaylistEntries(String id, List<int> entryIds, int revision) =>
      rust_playlists.groupPlaylistEntries(
        id: id,
        entryIds: Int64List.fromList(entryIds),
        expectedRevision: _b(revision),
      );
  @override
  void ungroupPlaylistEntries(
    String id,
    BigInt groupId,
    List<int>? entryIds,
    int revision,
  ) => rust_playlists.ungroupPlaylistEntries(
    id: id,
    groupId: groupId,
    entryIds: entryIds == null ? null : Int64List.fromList(entryIds),
    expectedRevision: _b(revision),
  );
  @override
  void renamePlaylistGroup(
    String id,
    BigInt groupId,
    String name,
    int revision,
  ) => rust_playlists.renamePlaylistGroup(
    id: id,
    groupId: groupId,
    name: name,
    expectedRevision: _b(revision),
  );
  @override
  void undoPlaylistEdit(String id, int revision) =>
      rust_playlists.undoPlaylistEdit(id: id, expectedRevision: _b(revision));
  @override
  void queueGroupLikePlaylist(String id) =>
      rust_playlists.queueGroupLikePlaylist(id: id);
  @override
  Future<String> duplicatePlaylist(String id) =>
      rust_playlists.duplicatePlaylist(id: id);
  @override
  Future<void> followPlaylist(String id) =>
      rust_playlists.followPlaylist(id: id);
  @override
  void unfollowPlaylist(String id) => rust_playlists.unfollowPlaylist(id: id);

  @override
  Future<void> dislike(String trackId) =>
      rust_playlists.dislike(trackId: trackId);
  @override
  void undislike(String trackId) => rust_playlists.undislike(trackId: trackId);
  @override
  List<String> dislikedTrackIds() => rust_playlists.dislikedTrackIds();

  @override
  Future<void> like(String trackId) => rust.like(trackId: trackId);
  @override
  Future<void> unlike(String trackId) => rust.unlike(trackId: trackId);
  @override
  Future<List<String>> likedAmong(List<String> trackIds) =>
      rust.likedAmong(trackIds: trackIds);
  @override
  List<String> likedTrackIds() => rust.likedTrackIds();
  @override
  int blockTrack(String trackId) => rust.blockTrack(trackId: trackId).toInt();
  @override
  void unblock(int blockId) => rust.unblock(blockId: blockId);
  @override
  List<({String trackId, int blockId, int createdAt})> trackBlocks() => [
    for (final b in rust.trackBlocks())
      (
        trackId: b.trackId,
        blockId: b.blockId.toInt(),
        createdAt: b.createdAt.toInt(),
      ),
  ];

  @override
  String uiPrefsJson() => rust.uiPrefsJson();
  @override
  void setUiPref(String key, String? valueJson) =>
      rust.setUiPref(key: key, valueJson: valueJson);

  @override
  Stream<List<LocalFolderDto>> localFolderEvents() =>
      rust_local.localFoldersEvents();
  @override
  List<TrackDto> localTracks() => rust_local.localTracks();
  @override
  Future<String> addLocalFolder(String path) =>
      rust_local.addLocalFolder(path: path);
  @override
  Future<void> removeLocalFolder(String folderId) =>
      rust_local.removeLocalFolder(folderId: folderId);
  @override
  Future<void> rescanLocalFolder(String folderId) =>
      rust_local.rescanLocalFolder(folderId: folderId);

  @override
  Future<LyricsDto> lyrics(String trackId) =>
      rust_info.lyrics(trackId: trackId);
  @override
  Future<CreditsDto> songCredits(String trackId) =>
      rust_info.songCredits(trackId: trackId);

  @override
  Stream<TuningDto> tuningEvents() => rust_tuning.tuningEvents();
  @override
  void tuningSetOutput(String id, String name, String kind) =>
      rust_tuning.tuningSetOutput(id: id, name: name, kind: kind);
  @override
  Future<List<HeadphoneDto>> tuningSearch(String query) =>
      rust_tuning.tuningSearch(query: query);
  @override
  Future<List<HeadphoneDto>> tuningGuess() => rust_tuning.tuningGuess();
  @override
  Future<List<HeadphoneSuggestionDto>> tuningSuggest(
    String? device,
    HeadphoneFormDto form,
  ) => rust_tuning.tuningSuggest(device: device, form: form);
  @override
  Future<void> tuningApply(String? device, String? target, bool mine) =>
      rust_tuning.tuningApply(device: device, target: target, mine: mine);
  @override
  void tuningSetEnabled(bool on) => rust_tuning.tuningSetEnabled(on_: on);
  @override
  void tuningSetMode(TuningModeDto mode) =>
      rust_tuning.tuningSetMode(mode: mode);
  @override
  void tuningCompare(bool original) =>
      rust_tuning.tuningCompare(original: original);
  @override
  void tuningRemove() => rust_tuning.tuningRemove();
  @override
  void tuningSetSpeaker(bool speaker) =>
      rust_tuning.tuningSetSpeaker(speaker: speaker);
  @override
  Future<void> tuningTestStart() => rust_tuning.tuningTestStart();
  @override
  void tuningTestPlay(bool sideB) => rust_tuning.tuningTestPlay(sideB: sideB);
  @override
  Future<void> tuningTestAnswer(TuningAnswerDto answer) =>
      rust_tuning.tuningTestAnswer(answer: answer);
  @override
  void tuningTestUndo() => rust_tuning.tuningTestUndo();
  @override
  void tuningTestCancel() => rust_tuning.tuningTestCancel();
  @override
  void hearingStart() => rust_tuning.hearingStart();
  @override
  Uint8List? hearingBeep() => rust_tuning.hearingBeep();
  @override
  void hearingAnswer(bool heard) => rust_tuning.hearingAnswer(heard: heard);
  @override
  void hearingVolumeChanged() => rust_tuning.hearingVolumeChanged();
  @override
  void hearingCancel() => rust_tuning.hearingCancel();
  @override
  void hearingSetEnabled(bool on) => rust_tuning.hearingSetEnabled(on_: on);
  @override
  void hearingRemove() => rust_tuning.hearingRemove();
  @override
  void loudnessPlayed(double secs, double? volumeDb) =>
      rust_tuning.loudnessPlayed(secs: secs, volumeDb: volumeDb);
  @override
  void loudnessSetWarnings(bool on, double limitDb) =>
      rust_tuning.loudnessSetWarnings(on_: on, limitDb: limitDb);
  @override
  void loudnessDismiss() => rust_tuning.loudnessDismiss();
  @override
  Stream<EqDto> eqEvents() => rust_eq.eqEvents();
  @override
  void eqSetOutput(String id) => rust_eq.eqSetOutput(id: id);
  @override
  void eqSetEnabled(bool on) => rust_eq.eqSetEnabled(on_: on);
  @override
  void eqSelect(String name) => rust_eq.eqSelect(name: name);
  @override
  void eqSetBand(int index, double gainDb) =>
      rust_eq.eqSetBand(index: index, gainDb: gainDb);
  @override
  void eqSave() => rust_eq.eqSave();
  @override
  void eqSetPreamp(double db) => rust_eq.eqSetPreamp(db: db);
  @override
  void eqSetAutoHeadroom(bool on) => rust_eq.eqSetAutoHeadroom(on_: on);
  @override
  void eqSetBypass(bool on) => rust_eq.eqSetBypass(on_: on);
  @override
  void eqAssign(String outputId, String profile) =>
      rust_eq.eqAssign(outputId: outputId, profile: profile);
}
