import 'package:app_api/app_api.dart';

import 'engine_app_api.dart';
import 'engine_port.dart';
import 'value.dart';

/// The listener's playlists as the screens see them, and the songs they dislike. The
/// engine keeps both; every change is read back from it.
class Playlists {
  Playlists(this._api);
  final EngineAppApi _api;
  EnginePort get _port => _api.port;

  List<LibraryPlaylistDto> _all = const [];
  int _loads = 0;

  /// The deleted playlist each undo notice brings back.
  final _undo = <String, String>{};

  final dislikedValue = Value<Set<String>>(const {});
  Set<String> get disliked => dislikedValue.current;

  /// Marks [trackId] as disliked or not, for the screens.
  void markDisliked(String trackId, bool on) => dislikedValue.set(
    Set.unmodifiable(
      on ? {...disliked, trackId} : ({...disliked}..remove(trackId)),
    ),
  );

  /// Reads the dislikes again: those of a moment come and go with it.
  void loadDisliked() {
    if (!_api.has('dislikes')) return;
    dislikedValue.set(Set.unmodifiable(_port.dislikedTrackIds()));
  }

  Future<void> start() async {
    loadDisliked();
    if (_api.has('playlists')) await load();
  }

  Future<void> load() async {
    final turn = ++_loads;
    final all = await _port.libraryPlaylists();
    if (turn != _loads) return;
    _all = all;
    for (final p in all) {
      for (final e in p.entries) {
        _api.tracks[e.track.id] = e.track;
      }
    }
    _api.publishLibrary();
    for (final p in all) {
      _api.showLibraryPlaylist(view(p));
    }
  }

  bool hasGroups(String id) =>
      _all.any((p) => p.id == id && p.groups.isNotEmpty);

  bool contains(String id) => _all.any((p) => p.id == id);

  List<Playlist> get views => [for (final p in _all) view(p)];

  Playlist view(LibraryPlaylistDto p) => (
    playlistId: p.id,
    revision: p.revision.toInt(),
    title: p.title,
    description: p.description,
    artwork: p.artworkUrl == null ? null : UrlArt(p.artworkUrl!),
    owner: p.own ? 'you' : p.owner ?? '',
    entries: [
      // An online playlist can hold the same song twice, so its position counts too.
      for (final (i, e) in p.entries.indexed)
        (
          entryId: e.entryId?.toString() ?? '$i:${e.track.id}',
          track: _api.view(e.track),
        ),
    ],
    totalDuration: p.entries.fold(
      0,
      (n, e) => n + (e.track.durationMs?.toInt() ?? 0),
    ),
    offlineState: null,
    smart: false,
    folderId: null,
    groups: [
      for (final g in p.groups)
        (
          groupId: '${g.groupId}',
          name: g.name,
          entryIds: [for (final e in g.entries) '$e'],
        ),
    ],
    editable: p.own,
  );

  /// Makes one change and shows the playlists as they are now. Throws what the engine
  /// threw for the change itself.
  Future<T> edit<T>(Future<T> Function(EnginePort port) change) async {
    try {
      return await change(_port);
    } finally {
      try {
        await load();
      } on Object catch (e) {
        _api.noticeWarning('Couldn\'t load your playlists: $e');
      }
    }
  }

  /// The contract has every edit carry a revision. Names and deletions don't change the
  /// songs, so the engine doesn't ask for it; an out-of-date screen is refused here.
  void check(String id, int revision) {
    final p = _all.where((p) => p.id == id).firstOrNull;
    if (p != null && p.revision.toInt() != revision) {
      throw const BridgeError(
        kind: 'stale_revision',
        message: 'The playlist changed',
        retryable: true,
      );
    }
  }

  Future<void> delete(String id, int revision) async {
    check(id, revision);
    final title = _all.where((p) => p.id == id).firstOrNull?.title ?? '';
    await edit((port) async => port.deletePlaylist(id));
    _api.showPlaylistGone(id);
    final notice = _api.addNotice('undo', 'Deleted “$title”', [id]);
    _undo[notice] = id;
  }

  /// Brings back what a notice is about. False when there is nothing to undo.
  Future<bool> undo(String noticeId) async {
    final id = _undo[noticeId];
    if (id == null) return false;
    await edit((port) async => port.undoDeletePlaylist(id));
    _undo.remove(noticeId);
    _api.dismissNotice(noticeId);
    return true;
  }
}
