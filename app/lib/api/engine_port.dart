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
export '../src/rust/api/info.dart' show CreditsDto, LyricLineDto, LyricsDto;
export '../src/rust/api/local.dart' show LocalFolderDto;

/// Everything [EngineAppApi] needs from the Rust engine. The production
/// implementation is [FrbEnginePort]; tests use a fake, so the adapter's logic
/// runs without the native library.
///
/// Calls throw [BridgeError] on failure.
abstract interface class EnginePort {
  Stream<EngineEventDto> events();
  QueueDto queueSnapshot();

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
  void queuePin(BigInt entryId, bool pinned, int expectedRevision);
  void queueClear(int expectedRevision);
  void queueSetRepeat(RepeatDto mode, int expectedRevision);
  void queueSetShuffle(bool on, int expectedRevision);
  void queueSetEndBehaviour(EndBehaviourDto end, int expectedRevision);

  Future<void> like(String trackId);
  void unlike(String trackId);
  List<String> likedTrackIds();
  int blockTrack(String trackId);
  void unblock(int blockId);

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
}

class FrbEnginePort implements EnginePort {
  const FrbEnginePort();

  static BigInt _b(int v) => BigInt.from(v);

  @override
  Stream<EngineEventDto> events() => rust_engine.engineEvents();
  @override
  QueueDto queueSnapshot() => rust_engine.queueSnapshot();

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
  Future<void> like(String trackId) => rust.like(trackId: trackId);
  @override
  void unlike(String trackId) => rust.unlike(trackId: trackId);
  @override
  List<String> likedTrackIds() => rust.likedTrackIds();
  @override
  int blockTrack(String trackId) => rust.blockTrack(trackId: trackId).toInt();
  @override
  void unblock(int blockId) => rust.unblock(blockId: blockId);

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
}
