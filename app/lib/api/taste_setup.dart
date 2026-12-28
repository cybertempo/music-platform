import 'dart:async';

import 'package:app_api/app_api.dart';

import 'engine_app_api.dart';
import 'engine_port.dart';
import 'value.dart';

/// The `taste` stream: the first-launch questions about languages and artists. The
/// engine stores every answer; this keeps the artist grid on screen.
class TasteSetup {
  TasteSetup(this.api);
  final EngineAppApi api;
  EnginePort get _e => api.port;

  static const _none = (
    status: TasteStatus.unavailable,
    languages: <TasteLanguage>[],
    query: '',
    artists: <TasteArtist>[],
    pickedArtists: <TasteArtist>[],
    loading: false,
    error: null,
  );
  final value = Value<Taste>(_none);

  /// Similar artists added next to one that is picked.
  static const similarShown = 6;

  /// Photos looked up at the same time, and failures after which it stops asking.
  static const _photosAtOnce = 3;
  static const _photoFailures = 3;

  List<TasteLanguageDto> _languages = const [];
  TasteDto? _saved;
  String _query = '';
  List<TasteArtistDto> _suggested = const [];
  List<TasteArtistDto> _found = const [];
  bool _loading = false;
  ErrorCode? _error;

  /// Bumped by every load and search, so an answer to an older one is dropped.
  int _turn = 0;

  /// Reads the saved answers. They also hold the mix ratio, which stays usable
  /// when the setup itself is [on] == false.
  void start({required bool on}) {
    try {
      final saved = _e.taste();
      api.sessionValue.set(EngineAppApi.sessionView(saved.familiarPercent));
      if (!on) return;
      _languages = _e.tasteLanguages();
      _saved = saved;
      _publish();
    } on Object catch (e) {
      api.noticeWarning('Couldn\'t load your music preferences: $e');
    }
  }

  void setLanguages(List<String> codes) {
    _e.setTasteLanguages(codes);
    _reread();
  }

  /// Popular artists for the picked languages, the listener's own picks first.
  Future<void> load() => _fetch('', () async {
    final found = await _e.suggestedArtists();
    return _unique([...?_saved?.artists, ...found]);
  });

  Future<void> search(String text) async {
    final query = text.trim();
    if (query.isEmpty) {
      if (_suggested.isEmpty) return load();
      _turn++;
      _query = '';
      _loading = false;
      _error = null;
      return _publish();
    }
    await _fetch(query, () async {
      // The UI sends every keystroke: ask only when the typing pauses.
      final turn = _turn;
      await Future<void>.delayed(api.searchPause);
      if (turn != _turn) return const [];
      final pages = await _e.search(query, SearchKindDto.artists);
      final found = [
        for (final p in pages)
          for (final i in p.items)
            if (i case SearchItemDto_Artist(
              :final id,
              :final name,
              :final artworkUrl,
            ))
              TasteArtistDto(id: id, name: name, artworkUrl: artworkUrl),
      ];
      final failed = pages.where((p) => p.error != null);
      if (found.isEmpty && failed.isNotEmpty) throw failed.first.error!;
      return _unique(found);
    });
  }

  Future<void> _fetch(
    String query,
    Future<List<TasteArtistDto>> Function() get,
  ) async {
    final turn = ++_turn;
    _query = query;
    _loading = true;
    _error = null;
    _publish();
    try {
      final found = await get();
      if (turn != _turn) return;
      if (query.isEmpty) {
        _suggested = found;
        unawaited(_loadPhotos(turn));
      } else {
        _found = found;
      }
    } on Object catch (e) {
      if (turn != _turn) return;
      _error = e is BridgeError ? EngineAppApi.codeOf(e) : ErrorCode.internal;
      if (query.isNotEmpty) _found = const [];
      rethrow;
    } finally {
      if (turn == _turn) {
        _loading = false;
        _publish();
      }
    }
  }

  void setArtist(String id, bool on) {
    final artist = [
      ..._found,
      ..._suggested,
      ...?_saved?.artists,
    ].where((a) => a.id == id).firstOrNull;
    if (artist == null) throw const FormatException('unknown artist');
    _e.setTasteArtist(artist, on);
    // One found by searching stays in the grid when the search is cleared.
    if (on) _suggested = _unique([..._suggested, artist]);
    _reread();
    if (on) unawaited(_addSimilar(id));
  }

  /// A failure only means nothing is added: the pick itself is saved.
  Future<void> _addSimilar(String id) async {
    final List<TasteArtistDto> similar;
    try {
      similar = await _e.similarArtists(id);
    } on Object {
      return;
    }
    final shown = {for (final a in _suggested) a.id};
    final fresh = [
      for (final a in similar)
        if (!shown.contains(a.id)) a,
    ].take(similarShown);
    final at = _suggested.indexWhere((a) => a.id == id);
    if (fresh.isEmpty || at < 0) return;
    _suggested = [
      ..._suggested.take(at + 1),
      ...fresh,
      ..._suggested.skip(at + 1),
    ];
    _publish();
  }

  /// Replaces the song covers on suggested artists with their photos, a few at a time
  /// and from the top, until the grid is replaced or the lookups keep failing.
  Future<void> _loadPhotos(int turn) async {
    final waiting = [for (final a in _suggested) a.id].iterator;
    var failures = 0;
    Future<void> worker() async {
      while (_suggestedTurn(turn) &&
          failures < _photoFailures &&
          waiting.moveNext()) {
        final id = waiting.current;
        try {
          final photo = await _e.artistPhoto(id);
          if (!_suggestedTurn(turn)) return;
          if (photo.artworkUrl == null) continue;
          _suggested = [
            for (final a in _suggested)
              a.id == id
                  ? TasteArtistDto(
                      id: id,
                      name: a.name,
                      artworkUrl: photo.artworkUrl,
                    )
                  : a,
          ];
          _saved = _e.taste();
          _publish();
        } on Object {
          failures++;
        }
      }
    }

    _photosFor = turn;
    await Future.wait([for (var i = 0; i < _photosAtOnce; i++) worker()]);
  }

  /// The load the photos belong to. Searching doesn't replace the suggestions, so
  /// their photos keep loading behind it.
  int _photosFor = 0;
  bool _suggestedTurn(int turn) => _photosFor == turn;

  void end({required bool skipped}) {
    _e.endTasteSetup(skipped: skipped);
    if (skipped) _photosFor = 0;
    _reread();
  }

  void _reread() {
    _saved = _e.taste();
    _publish();
  }

  static List<TasteArtistDto> _unique(List<TasteArtistDto> list) {
    final seen = <String>{};
    return [
      for (final a in list)
        if (seen.add(a.id)) a,
    ];
  }

  void _publish() {
    final saved = _saved;
    if (saved == null) return;
    final picked = {for (final a in saved.artists) a.id};
    TasteArtist view(TasteArtistDto a) => (
      artistId: a.id,
      name: a.name,
      artwork: a.artworkUrl == null ? null : UrlArt(a.artworkUrl!),
      picked: picked.contains(a.id),
    );
    value.set((
      status: switch (saved.status) {
        TasteStatusDto.needed => TasteStatus.needed,
        TasteStatusDto.skipped => TasteStatus.skipped,
        TasteStatusDto.done => TasteStatus.done,
      },
      languages: [
        for (final l in _languages)
          (
            code: l.code,
            name: l.name,
            nativeName: l.nativeName,
            picked: saved.languages.contains(l.code),
          ),
      ],
      query: _query,
      artists: [for (final a in _query.isEmpty ? _suggested : _found) view(a)],
      pickedArtists: [for (final a in saved.artists) view(a)],
      loading: _loading,
      error: _error,
    ));
  }
}
