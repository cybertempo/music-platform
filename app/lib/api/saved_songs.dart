import 'dart:async';

import 'package:app_api/app_api.dart';

import 'engine_app_api.dart';
import 'engine_port.dart';
import 'value.dart';

/// Songs saved for offline use: which ones, what came with them and where they live.
/// The engine owns the files; this shows them.
class SavedSongs {
  SavedSongs(this.api);
  final EngineAppApi api;
  EnginePort get _e => api.port;

  final settings = Value<DownloadSettings>((
    quality: Quality.best,
    wifiOnly: false,
    storageLimit: 0,
    extras: const {},
    folder: '',
    folderWorks: true,
    moving: null,
  ));

  /// Covers on this device, by track, for showing them with no network.
  Map<String, String> covers = const {};
  int bytes = 0;

  final _extras = <String, Value<List<Extra>>>{};
  bool _on = false;

  StreamSubscription<void> start() {
    refresh();
    _on = true;
    return _e.downloadsEvents().listen(
      (_) => refresh(),
      onError: (Object e) => api.noticeWarning('Downloads unavailable: $e'),
    );
  }

  /// Reads everything about downloads again and updates the screens that show it.
  void refresh() {
    final DownloadsDto d;
    try {
      d = _e.downloads();
    } on Object catch (e) {
      if (!_on) api.noticeWarning('Couldn\'t load your downloads: $e');
      return; // Keep showing the last known state.
    }
    final s = settings.current;
    if (!d.folderWorks && s.folderWorks) {
      api.noticeWarning(
        'Songs couldn\'t be saved in ${d.folder}, so they are kept inside the app.',
      );
    }
    settings.set((
      quality: s.quality,
      wifiOnly: s.wifiOnly,
      storageLimit: s.storageLimit,
      extras: _sameOr(s.extras, {
        for (final x in d.extras) _kind(x.kind): x.on_,
      }),
      folder: d.folder,
      folderWorks: d.folderWorks,
      moving: switch (d.moving) {
        final m? => (done: m.$1, total: m.$2),
        null => null,
      },
    ));
    api.saved
      ..clear()
      ..addAll(d.songs.map((s) => s.trackId));
    covers = {for (final s in d.songs) s.trackId: ?s.coverUrl};
    bytes = d.bytes.toInt();
    for (final e in _extras.entries) {
      e.value.set(_sameList(e.value.current, _read(e.key)));
    }
    api.republishTracks();
    final unknown = [
      for (final id in api.saved)
        if (!api.tracks.containsKey(id)) id,
    ];
    if (unknown.isNotEmpty) unawaited(api.loadTrackDetails(unknown));
  }

  Read<List<Extra>> extras(String trackId) =>
      _extras.putIfAbsent(trackId, () => Value(_read(trackId)));

  List<Extra> _read(String trackId) {
    try {
      return List.unmodifiable([
        for (final x in _e.savedExtras(trackId))
          (
            kind: _kind(x.kind),
            state: x.off
                ? ExtraState.off
                : x.missing != null
                ? ExtraState.missing
                : ExtraState.ready,
            reason: switch (x.missing) {
              null => null,
              'waiting' => 'On its way',
              'needs_wifi' => 'Waiting for Wi-Fi',
              'not_found' => 'Not found for this song',
              'turned_off' => 'Turned off in the app',
              _ => 'Couldn\'t be reached, will try again',
            },
            storageUsed: x.bytes.toInt(),
          ),
      ]);
    } on Object {
      return const [];
    }
  }

  Future<void> setExtra(ExtraKind kind, bool on, bool applyToExisting) async {
    final k = SavedExtraKindDto.values.firstWhere(
      (k) => _kind(k) == kind,
      orElse: () => throw const BridgeError(
        kind: 'unsupported',
        message: 'This can\'t be saved with songs yet.',
        retryable: false,
      ),
    );
    await _e.setDownloadExtra(k, on, applyToExisting);
    refresh();
  }

  static ExtraKind _kind(SavedExtraKindDto k) => switch (k) {
    SavedExtraKindDto.info => ExtraKind.songInfo,
    SavedExtraKindDto.artwork => ExtraKind.artwork,
    SavedExtraKindDto.lyrics => ExtraKind.lyrics,
    SavedExtraKindDto.credits => ExtraKind.credits,
  };

  /// Keeps the old object when nothing changed, so screens don't rebuild.
  static Map<ExtraKind, bool> _sameOr(
    Map<ExtraKind, bool> old,
    Map<ExtraKind, bool> now,
  ) =>
      old.length == now.length &&
          now.entries.every((e) => old[e.key] == e.value)
      ? old
      : Map.unmodifiable(now);

  static List<Extra> _sameList(List<Extra> old, List<Extra> now) {
    if (old.length != now.length) return now;
    for (var i = 0; i < now.length; i++) {
      if (old[i] != now[i]) return now;
    }
    return old;
  }
}
