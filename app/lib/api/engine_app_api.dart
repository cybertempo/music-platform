import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:app_api/app_api.dart';
import 'package:flutter/foundation.dart' show listEquals;

import '../platform/audio_focus.dart';
import '../platform/beep_player.dart';
import '../platform/blocked_networks.dart';
import '../diagnostics/diagnostics.dart';
import '../diagnostics/wording.dart';
import '../platform/phone_volume.dart';
import '../platform/crash_log.dart';
import '../player/master_volume.dart';
import '../player/player_backend.dart';
import '../update/updater.dart';
import 'check_volume.dart';
import 'engine_commands.dart';
import 'engine_port.dart';
import 'data_saver.dart';
import 'moment_mode.dart';
import 'playlists.dart';
import 'taste_setup.dart';
import 'value.dart';

/// The production [AppApi]: the Luma screens talking to the Rust engine.
///
/// What the engine already does is real: playback, queue, search, likes,
/// blocks, saving and UI preferences. Everything else is honest about not
/// existing yet: later-milestone streams are [Unsupported], other streams are
/// empty, and their commands answer `Rejected(ErrorCode.unsupported)`.
class EngineAppApi implements AppApi {
  EngineAppApi(
    this.port, {
    required this.player,
    int Function()? now,
    this.pickFolder,
    this.openSetting,
    this.blockedNetworks,
    this.searchPause = const Duration(milliseconds: 400),
    this.crashEntries,
    this.exportText,
    this.beeps,
    this.reporter,
    this.phoneVolume,
    this.checkVolumeFile,
    this.appVersion = '',
    this.osLabel = '',
    MasterVolume? volume,
  }) : masterVolume = volume ?? MasterVolume(),
       _now = now ?? (() => DateTime.now().millisecondsSinceEpoch) {
    commands = EngineCommands(this);
  }

  final EnginePort port;
  final PlayerBackend player;

  /// What the listener set the volume to. [player] follows it.
  final MasterVolume masterVolume;
  final int Function() _now;

  /// Opens the shell's folder picker and returns the chosen path, or null if the
  /// listener cancels. Null where there is no picker yet (Android), so
  /// `addLocalFolder` answers `unsupported`. The path goes to the engine only.
  final Future<String?> Function()? pickFolder;

  /// Opens one of the phone's settings pages for the app (`localFiles`,
  /// `notifications`, `batteryOptimisation`). Returns false if it can't.
  final Future<bool> Function(String setting)? openSetting;

  /// What to do on a network YouTube refuses. Null where songs don't come that way.
  final BlockedNetworks? blockedNetworks;

  /// How long typing must pause before a search goes out. The UI sends a search
  /// on every keystroke; without this pause, "gods plan" would ask YouTube nine
  /// times, flash results for half-typed words, fill recent searches with them
  /// and make the provider's bot check likelier.
  final Duration searchPause;

  /// What the crash recorder kept (see CrashLog). Null: diagnostics unsupported.
  final Future<List<CrashEntry>> Function({bool details})? crashEntries;

  /// Hands the crash report to the listener: copy on the phone, a save dialog on
  /// desktop. Returns false if they cancel. The report never leaves the device
  /// by itself.
  final Future<bool> Function(String text)? exportText;

  /// Plays the hearing check's beeps. Null: the check is unsupported.
  final BeepPlayer? beeps;

  /// The song that broke and the reports of what went wrong. Null: neither is shown.
  final Diagnostics? reporter;
  /// The phone's own volume. Null: not known (desktop).
  final PhoneVolume? phoneVolume;
  final File? checkVolumeFile;
  final String appVersion;
  final String osLabel;
  @override
  late final EngineCommands commands;

  final _subs = <StreamSubscription<Object?>>[];

  // ---- state the adapter keeps ---------------------------------------------------

  /// Every track the adapter has seen, by ID, so views can be built without
  /// asking the engine again. The oldest that nothing shows are forgotten, see
  /// [remember].
  final tracks = <String, TrackDto>{};

  /// How many tracks are kept beyond the ones a list needs.
  static const spareTracks = 1000;

  void remember(Iterable<TrackDto> list) {
    for (final t in list) {
      // Taken out first, so the newest are last.
      tracks.remove(t.id);
      tracks[t.id] = t;
    }
  }

  /// Called after a list was replaced.
  void _forgetTracks() {
    if (_compared.length > tracks.length + 4 * spareTracks) {
      final onPages = _pageTrackIds();
      bool gone(String id) => !tracks.containsKey(id) && !onPages.contains(id);
      _compared.removeWhere(gone);
      _alsoLiked.removeWhere(gone);
    }
    // Not on every call: this looks at all of them.
    final lists =
        liked.length + saved.length + blocked.length + localTrackIds.length;
    if (tracks.length < lists + searchTrackIds.length + 2 * spareTracks) return;
    final shown = {
      ...liked,
      ...saved,
      ...blocked.keys,
      ...localTrackIds,
      ...searchTrackIds,
      for (final e in queueDto?.entries ?? const <QueueEntryDto>[]) e.track.id,
    };
    final spare = [
      for (final id in tracks.keys)
        if (!shown.contains(id)) id,
    ];
    if (spare.length <= spareTracks) return;
    spare.take(spare.length - spareTracks).forEach(tracks.remove);
  }

  /// The listener paused, also when the music was silent already.
  final listenerPauses = StreamController<void>.broadcast();

  /// The liked songs, newest first, each recording once.
  final liked = <String>{};

  /// Other entries of the liked songs, among those shown. YouTube Music has many songs
  /// more than once, and a like counts for all of them.
  final _alsoLiked = <String>{};

  bool isLiked(String trackId) =>
      liked.contains(trackId) || _alsoLiked.contains(trackId);

  /// Goes up with every like and unlike: answers from before one are out of date.
  int _likeRound = 0;

  /// Every song shown so far: the engine was asked whether it is a liked one, or will
  /// be with the next like.
  final _compared = <String>{};
  final _unmarked = <String>{};

  /// The like mark for a song about to be shown. If it's new, the engine is asked, and
  /// the views are updated if it is another upload of a liked song.
  bool _likeMark(String id) {
    if (_compared.add(id) && liked.isNotEmpty) {
      if (_unmarked.isEmpty) scheduleMicrotask(_markNew);
      _unmarked.add(id);
    }
    return isLiked(id);
  }

  Set<String> _pageTrackIds() => {
    for (final v in _albums.values)
      for (final t in v.current?.tracks ?? const <TrackView>[]) t.trackId,
    for (final v in _artists.values)
      for (final t in v.current?.topTracks ?? const <TrackView>[]) t.trackId,
    for (final v in _playlists.values)
      if (v.current case final p?)
        for (final e in p.entries) e.track.trackId,
    for (final s in homeValue.current)
      for (final i in s.items)
        if (i.track case final t?) t.trackId,
  };

  Future<void> _markNew() async {
    final round = _likeRound;
    final ids = _unmarked.toList();
    _unmarked.clear();
    final List<String> found;
    try {
      found = await port.likedAmong(ids);
    } on Object {
      return; // Only the marks of other uploads are missing.
    }
    if (round != _likeRound) return;
    final before = _alsoLiked.length;
    _alsoLiked.addAll(found.where((id) => !liked.contains(id)));
    if (_alsoLiked.length != before) republishTracks();
  }

  /// After a like, unlike or dislike of [trackId] was stored.
  Future<void> likeChanged(String trackId, {required bool on}) async {
    final round = ++_likeRound;
    _alsoLiked.remove(trackId);
    on ? liked.add(trackId) : liked.remove(trackId);
    try {
      final list = port.likedTrackIds();
      final asked = _compared.toList();
      final all = list.isEmpty
          ? const <String>[]
          : await port.likedAmong(asked);
      if (round != _likeRound) return;
      liked
        ..clear()
        ..addAll(list);
      _alsoLiked
        ..removeAll(asked) // Not those that came since: they were asked for.
        ..addAll(all.where((id) => !liked.contains(id)));
      // The list may show another entry of a song than before.
      unawaited(loadTrackDetails(liked.where((id) => id != trackId)));
    } on Object {
      // It is stored. Only the marks of other uploads may be out of date.
    }
  }

  final saved = <String>{};

  /// The Local files list, in the engine's order (by title).
  List<String> localTrackIds = const [];

  /// Song count and scan state the list was last read at, so scan progress
  /// ticks don't re-read it.
  (int, bool)? _localSeen;

  /// Why the library couldn't be opened, if it couldn't.
  String? libraryProblem;

  /// How far the player's position may drift from the clock's estimate before
  /// it is published again.
  static const positionTolerance = 300;
  final blocked = <String, int>{};

  /// When each blocked song was blocked, in milliseconds since 1970.
  final blockedAt = <String, int>{};
  QueueDto? queueDto;
  Status status = Status.idle;
  ErrorCode? errorCode;
  int positionMs = 0;
  int sampledAt = 0;
  int? playerDurationMs;

  /// Search state: the tracks shown, in order, and each source's next page.
  List<String> searchTrackIds = const [];
  final searchCont = <String, String>{};

  /// Starts listening to the engine and the player, and loads what's saved.
  void start() {
    _subs.add(port.events().listen(onEngineEvent));
    _subs.add(player.events.listen(onPlayerEvent));
    unawaited(refreshDiagnostics());
    _subs.add(
      port.localFolderEvents().listen((list) {
        localFoldersValue.set([for (final f in list) folderView(f)]);
        refreshLocalFiles(list);
      }, onError: (Object e) => noticeWarning('Music folders unavailable: $e')),
    );
    _subs.add(
      port.tuningEvents().listen(
        onTuning,
        onError: (Object e) =>
            noticeWarning('Headphone tuning unavailable: $e'),
      ),
    );
    _subs.add(
      port.eqEvents().listen(
        onEq,
        onError: (Object e) => noticeWarning('Equalizer unavailable: $e'),
      ),
    );
    try {
      enabled = port.enabledFeatures();
      publishFeatures();
      reporter?.start(reporting: has('diagnostics'));
      playbackModesValue.set(_modes(equalizer: has('equalizer')));
      if (has('blocked_networks')) blockedNetworks?.start();
    } on Object catch (e) {
      noticeWarning('Couldn\'t load saved settings: $e');
    }
    tasteSetup.start(on: has('taste_setup'));
    momentMode.start(on: has('moment_mode'));
    dataSaverControl.start(on: has('data_saver'));
    try {
      libraryProblem = port.libraryProblem();
      if (libraryProblem case final p?) {
        noticeWarning(
          'Your library couldn\'t be opened, so changes won\'t be kept. '
          'Nothing in it was deleted. ($p)',
        );
        unawaited(refreshDiagnostics());
      }
    } on Object {
      // Engine not started.
    }
    var settingsRead = true;
    try {
      final prefs = jsonDecode(port.uiPrefsJson());
      if (prefs is Map<String, dynamic>) {
        uiPrefsValue.set(
          Map<String, Object>.unmodifiable(
            prefs.map((k, v) => MapEntry(k, v as Object)),
          ),
        );
      } else {
        settingsRead = false;
      }
    } on Object catch (e) {
      noticeWarning('Couldn\'t load saved settings: $e');
      settingsRead = false;
    }
    try {
      liked.addAll(port.likedTrackIds());
      saved.addAll(port.savedTrackIds());
      for (final b in port.trackBlocks()) {
        blocked[b.trackId] = b.blockId;
        blockedAt[b.trackId] = b.createdAt;
      }
      publishBlocks();
    } on Object catch (e) {
      noticeWarning('Couldn\'t load saved settings: $e');
    }
    _restoreVolume(settingsRead: settingsRead);
    _readPosition(); // Play goes on from where the last session was.
    refreshQueue();
    unawaited(loadTrackDetails([...liked, ...saved, ...blocked.keys]));
    unawaited(
      playlists.start().catchError(
        (Object e) => noticeWarning('Couldn\'t load your playlists: $e'),
      ),
    );
  }

  /// The UI preference that remembers the volume.
  static const volumePref = 'player.volume';

  /// The volume at start when the listener's own can't be read.
  static const carefulVolume = 30;

  /// Sets the volume the listener chose, and remembers it for the next start.
  Future<void> chooseVolume(int volume) async {
    final done = masterVolume.choose(volume);
    publishPlayback();
    final chosen = masterVolume.chosen;
    try {
      port.setUiPref(volumePref, jsonEncode(chosen));
      uiPrefsValue.set(
        Map.unmodifiable({...uiPrefs.current, volumePref: chosen}),
      );
    } on Object catch (e) {
      noticeWarning('Couldn\'t remember the volume: $e');
    }
    await done;
  }

  /// Before anything plays.
  void _restoreVolume({required bool settingsRead}) {
    final saved = uiPrefs.current[volumePref];
    final int volume;
    if (saved is num && saved.isFinite) {
      volume = saved.round();
    } else if (saved == null && settingsRead && libraryProblem == null) {
      volume = 100; // Never set: the phone's volume decides.
    } else {
      volume = carefulVolume; // It may have been low, or muted.
    }
    // If the player can't take it now, it is set before anything plays.
    masterVolume.choose(volume).ignore();
    publishPlayback();
  }

  /// Re-reads the Local files list when a scan finishes or the song count
  /// changes (a folder added or removed).
  void refreshLocalFiles(List<LocalFolderDto> folders) {
    final seen = (
      folders.fold<int>(0, (n, f) => n + f.trackCount),
      folders.any((f) => f.scanning),
    );
    if (seen == _localSeen || seen.$2) return;
    _localSeen = seen;
    try {
      final list = port.localTracks();
      remember(list);
      localTrackIds = [for (final t in list) t.id];
    } on Object catch (e) {
      noticeWarning('Couldn\'t list your music files: $e');
      return;
    }
    publishLibrary();
  }

  /// Fetches details for tracks known only by ID (liked or saved before this
  /// launch), so their lists aren't empty after a restart.
  Future<void> loadTrackDetails(Iterable<String> ids) async {
    var found = false;
    for (final id in ids.toSet()) {
      if (tracks.containsKey(id)) continue;
      try {
        remember([await port.track(id)]);
        found = true;
      } on Object catch (_) {
        // Shown once details arrive another way; an unknown ID isn't an error.
      }
    }
    if (found) republishTracks();
  }

  Future<void> dispose() async {
    unawaited(checkVolume.end());
    dataSaverControl.dispose();
    for (final s in _subs) {
      // FRB stream cancels complete only when Rust drops the sink; don't await.
      unawaited(s.cancel());
    }
  }

  // ---- events ------------------------------------------------------------------

  void onEngineEvent(EngineEventDto e) {
    switch (e) {
      case EngineEventDto_QueueUpdated():
      case EngineEventDto_TrackChanged():
        refreshQueue();
        momentMode.refresh();
      case EngineEventDto_PlaybackStateChanged(:final state):
        // Positions are published only on drift, so carry the clock's estimate
        // across the change: a pause must show where the song stopped, and
        // playing again counts from now.
        final now = _now();
        if (status == Status.playing) positionMs += now - sampledAt;
        sampledAt = now;
        final before = status;
        status = statusOf(state);
        _endCheckForMusic(before);
        if (status != Status.error) errorCode = null;
        if (status == Status.loading || status == Status.idle) {
          _readPosition(); // Not always the beginning.
          playerDurationMs = null;
        }
        publishPlayback();
      case EngineEventDto_PlaybackFailed(:final error):
        status = Status.error;
        errorCode = codeOf(error);
        publishPlayback();
      case EngineEventDto_Warning(:final message):
        noticeWarning(message);
      case EngineEventDto_SongSkipped(:final trackId, :final error):
        noticeSkipped(trackId, error);
      case EngineEventDto_Lagged():
        refreshQueue();
      case EngineEventDto_Other():
        break;
    }
  }

  void _readPosition() {
    try {
      positionMs = port.playbackPosition();
    } on Object {
      positionMs = 0; // Engine not started.
    }
    sampledAt = _now();
  }

  /// The listener moved to [ms]. A player that has no song loaded says nothing about it.
  void soughtTo(int ms) {
    if (currentEntry == null || !_still) return;
    positionMs = ms;
    sampledAt = _now();
    publishPlayback();
  }

  bool get _still => switch (status) {
    Status.idle || Status.paused || Status.error => true,
    _ => false,
  };

  /// Before Android may close the app without a word: its window goes out of sight.
  void onHidden() {
    try {
      port.saveSession();
    } on Object catch (e) {
      noticeWarning('Couldn\'t keep your place in the song: $e');
    }
  }

  void onPlayerEvent(BackendEvent e) {
    // While the next song loads, the player still reports the previous one's
    // position and length; showing them would put the old timeline under the
    // new title.
    if (status == Status.loading) return;
    // An empty player is at 0, which isn't where Play will start.
    if (status == Status.idle &&
        e is BackendPosition &&
        e.position == Duration.zero) {
      return;
    }
    switch (e) {
      case BackendPosition(:final position):
        // The screens move the position on by the clock between samples, so a
        // tick that only confirms that adds nothing. Publish only when the
        // player's position differs from where the clock says it is (a seek,
        // a stall, a new song): the player reports many times a second, and
        // each publish rebuilds every playback watcher (audit M21).
        final now = _now();
        final expected =
            positionMs + (status == Status.playing ? now - sampledAt : 0);
        if ((position.inMilliseconds - expected).abs() < positionTolerance) {
          return;
        }
        positionMs = position.inMilliseconds;
        sampledAt = now;
        publishPlayback();
      case BackendDuration(:final duration):
        playerDurationMs = duration.inMilliseconds;
        publishPlayback();
      default:
        break;
    }
  }

  void refreshQueue() {
    try {
      final q = port.queueSnapshot();
      // While stopped, removing the current song can leave another one current: the
      // old song's place and length aren't its.
      if (status != Status.playing &&
          queueDto != null &&
          queueDto!.current != q.current) {
        positionMs = 0;
        sampledAt = _now();
        playerDurationMs = null;
      }
      queueDto = q;
      remember([for (final e in q.entries) e.track]);
      _forgetTracks();
    } on Object {
      // Engine not started: keep the empty queue.
    }
    publishQueue();
    publishPlayback();
  }

  /// Rebuilds every view that shows tracks (after a like, save, ...).
  void republishTracks() {
    publishQueue();
    publishPlayback();
    publishLibrary();
    publishSearch(searchValue.current);
    momentMode.refresh();
    _publishBanned();
    _republishPages();
  }

  /// Brings the like and saved marks up to date on Home and on every album, artist and
  /// playlist that was opened: their songs can be liked without playing them. Pages
  /// without a changed song are left alone.
  void _republishPages() {
    for (final v in _albums.values) {
      final a = v.current;
      if (a == null || !a.tracks.any(_outdated)) continue;
      v.set((
        title: a.title,
        artists: a.artists,
        year: a.year,
        filmYear: a.filmYear,
        artwork: a.artwork,
        tracks: a.tracks.map(_marked).toList(),
        totalDuration: a.totalDuration,
        offlineState: a.offlineState,
      ));
    }
    for (final v in _artists.values) {
      final a = v.current;
      if (a == null || !a.topTracks.any(_outdated)) continue;
      v.set((
        name: a.name,
        romanizedName: a.romanizedName,
        artwork: a.artwork,
        topTracks: a.topTracks.map(_marked).toList(),
        albums: a.albums,
        singles: a.singles,
        appearsOn: a.appearsOn,
        relatedArtists: a.relatedArtists,
        blocked: a.blocked,
      ));
    }
    for (final v in _playlists.values) {
      final p = v.current;
      if (p == null || !p.entries.any((e) => _outdated(e.track))) continue;
      v.set((
        playlistId: p.playlistId,
        revision: p.revision,
        title: p.title,
        description: p.description,
        artwork: p.artwork,
        owner: p.owner,
        entries: [
          for (final e in p.entries)
            (entryId: e.entryId, track: _marked(e.track)),
        ],
        totalDuration: p.totalDuration,
        offlineState: p.offlineState,
        smart: p.smart,
        folderId: p.folderId,
        editable: p.editable,
      ));
    }
    bool old(MediaItem i) => i.track != null && _outdated(i.track!);
    if (!homeValue.current.any((s) => s.items.any(old))) return;
    homeValue.set([
      for (final s in homeValue.current)
        (
          shelfId: s.shelfId,
          kind: s.kind,
          title: s.title,
          items: [
            for (final i in s.items)
              if (!old(i))
                i
              else
                (
                  kind: i.kind,
                  id: i.id,
                  title: i.title,
                  romanizedTitle: i.romanizedTitle,
                  subtitle: i.subtitle,
                  artwork: i.artwork,
                  track: _marked(i.track!),
                ),
          ],
          loading: s.loading,
          error: s.error,
        ),
    ]);
  }

  bool _outdated(TrackView t) =>
      t.liked != isLiked(t.trackId) || t.offlineState != _offline(t.trackId);

  OfflineState? _offline(String id) =>
      saved.contains(id) ? OfflineState.ready : null;

  TrackView _marked(TrackView t) => (
    trackId: t.trackId,
    title: t.title,
    romanizedTitle: t.romanizedTitle,
    artists: t.artists,
    album: t.album,
    artwork: t.artwork,
    durationMs: t.durationMs,
    sourceLabel: t.sourceLabel,
    versionLabel: t.versionLabel,
    availability: t.availability,
    reason: t.reason,
    offlineState: _offline(t.trackId),
    liked: _likeMark(t.trackId),
    inListenLater: t.inListenLater,
  );

  void noticeWarning(String message, {List<String> about = const []}) =>
      addNotice('warning', message, about);

  void dismissNotice(String noticeId) => noticesValue.set([
    for (final n in noticesValue.current)
      if (n.noticeId != noticeId) n,
  ]);

  /// Shows a notice for ten seconds and returns its ID.
  String addNotice(String kind, String message, List<String> relatedIds) {
    final n = noticesValue.current;
    final id = '$kind-${_now()}-${_notices++}';
    noticesValue.set([
      ...n.where((x) => x.expiresAt > _now()),
      (
        noticeId: id,
        kind: kind,
        textCode: message,
        relatedIds: relatedIds,
        expiresAt: _now() + 10000,
      ),
    ]);
    return id;
  }

  /// Says which song was passed over and why: otherwise it just seems to be missing.
  void noticeSkipped(String trackId, BridgeError error) {
    final t = tracks[trackId];
    final why = songProblem(
      switch (error.kind) {
        'offline' => 'no_internet',
        'network' || 'rate_limited' || 'internal' => error.kind,
        'io' => 'internal',
        'blocked_by_provider' => 'blocked',
        _ => 'gone',
      },
      error: error.kind,
      source: sourceLabel(t?.source ?? trackId.split(':').first),
      local: trackId.startsWith('local:'),
    );
    noticeWarning(
      'Skipped ${t == null ? 'a song' : '“${t.title}”'}: ${why.title}',
      about: [trackId],
    );
  }

  int _notices = 0;

  // ---- mapping -------------------------------------------------------------------

  static Status statusOf(PlaybackStateDto s) => switch (s) {
    PlaybackStateDto.idle => Status.idle,
    PlaybackStateDto.loading => Status.loading,
    PlaybackStateDto.buffering => Status.buffering,
    PlaybackStateDto.playing => Status.playing,
    PlaybackStateDto.paused => Status.paused,
    PlaybackStateDto.ended => Status.ended,
    PlaybackStateDto.error => Status.error,
  };

  /// The engine's error kinds use the contract's names, except a few.
  static ErrorCode codeOf(BridgeError e) => switch (e.kind) {
    'auth_required' => ErrorCode.needs_sign_in,
    'io' => ErrorCode.internal,
    final k => ErrorCode.values.firstWhere(
      (c) => c.name == k,
      orElse: () => ErrorCode.internal,
    ),
  };

  static String sourceLabel(String source) => switch (source) {
    'ytmusic' => 'YouTube Music',
    'youtube' => 'YouTube',
    'local' => 'On this device',
    final s => s,
  };

  TrackView view(TrackDto t) => (
    trackId: t.id,
    title: t.title,
    romanizedTitle: null,
    artists: [
      for (final a in t.artists)
        (artistId: a.id ?? 'name:${a.name}', name: a.name, romanizedName: null),
    ],
    album: (albumId: t.albumId, title: t.album ?? ''),
    artwork: t.artworkUrl == null ? null : UrlArt(t.artworkUrl!),
    durationMs: t.durationMs?.toInt() ?? 0,
    sourceLabel: sourceLabel(t.source),
    versionLabel: '',
    availability: Availability.available,
    reason: null,
    offlineState: _offline(t.id),
    liked: _likeMark(t.id),
    inListenLater: false,
  );

  // ---- albums, artists, playlists -------------------------------------------------

  late final _albums = ValueCache<Album?>(
    () => null,
    onForget: (id) => _collectionTrackIds.remove('album:$id'),
  );
  late final _lyrics = ValueCache<Lyrics>(
    () => noLyrics,
    onForget: (id) {
      _lyricsAsked.remove(id);
      _lyricsFailed.remove(id);
    },
  );
  final _lyricsAsked = <String>{};

  /// Goes up when lyrics are turned on or off. A lookup from before that has nothing to
  /// say any more, whether it found something or failed.
  int _lyricsRound = 0;
  final _lyricsFailed = <String, ({int count, DateTime retryAt})>{};

  /// The wait after a track's first failed lyrics lookup; it doubles with each
  /// further failure, up to [lyricsRetryMax]. Screens rebuild often, so without a
  /// wait a failing lookup would repeat on every rebuild.
  Duration lyricsRetryBase = const Duration(seconds: 30);
  static const lyricsRetryMax = Duration(minutes: 30);
  late final _details = ValueCache<Details?>(
    () => null,
    onForget: (id) => _detailsAsked.remove(id),
  );
  final _detailsAsked = <String>{};
  final _artists = ValueCache<Artist?>(() => null);
  late final _playlists = ValueCache<Playlist?>(
    () => null,
    onForget: (id) => _collectionTrackIds.remove('playlist:$id'),
  );
  final _collectionTrackIds = <String, List<String>>{};

  /// The track IDs of an album or playlist that was opened, in order, for
  /// "play from here". Null when it hasn't been opened.
  List<String>? collectionTrackIds(String kind, String id) =>
      _collectionTrackIds['$kind:$id'];

  void applyAlbum(String requestedId, AlbumDto a) {
    final rows = [for (final t in a.tracks) view(t)];
    _collectionTrackIds['album:$requestedId'] = [
      for (final t in a.tracks) t.id,
    ];
    (album(requestedId) as Value<Album?>).set((
      title: a.title,
      artists: [for (final x in a.artists) x.name],
      year: a.year ?? 0,
      filmYear: null,
      artwork: a.artworkUrl == null ? null : UrlArt(a.artworkUrl!),
      tracks: rows,
      totalDuration: a.totalDurationMs.toInt(),
      offlineState: null,
    ));
  }

  void applyArtist(String requestedId, ArtistDto a) {
    (artist(requestedId) as Value<Artist?>).set((
      name: a.name,
      romanizedName: null,
      artwork: a.artworkUrl == null ? null : UrlArt(a.artworkUrl!),
      topTracks: [for (final t in a.topTracks) view(t)],
      albums: [
        for (final x in a.albums)
          (
            kind: MediaKind.album,
            id: x.id,
            title: x.title,
            romanizedTitle: null,
            subtitle: x.year?.toString() ?? '',
            artwork: x.artworkUrl == null ? null : UrlArt(x.artworkUrl!),
            track: null,
          ),
      ],
      singles: const [],
      appearsOn: const [],
      relatedArtists: const [],
      blocked: false,
    ));
  }

  void showLibraryPlaylist(Playlist p) {
    _collectionTrackIds['playlist:${p.playlistId}'] = [
      for (final e in p.entries) e.track.trackId,
    ];
    (playlist(p.playlistId) as Value<Playlist?>).set(p);
  }

  void showPlaylistGone(String id) {
    _collectionTrackIds.remove('playlist:$id');
    (playlist(id) as Value<Playlist?>).set(null);
  }

  void applyPlaylist(String requestedId, PlaylistDto p) {
    _collectionTrackIds['playlist:$requestedId'] = [
      for (final t in p.tracks) t.id,
    ];
    (playlist(requestedId) as Value<Playlist?>).set((
      playlistId: requestedId,
      revision: 0,
      title: p.title,
      description: p.description ?? '',
      artwork: p.artworkUrl == null ? null : UrlArt(p.artworkUrl!),
      owner: p.owner ?? '',
      // Position-based IDs: a source playlist can hold the same song twice.
      entries: [
        for (final (i, t) in p.tracks.indexed)
          (entryId: '$i:${t.id}', track: view(t)),
      ],
      totalDuration: p.totalDurationMs.toInt(),
      offlineState: null,
      smart: false,
      folderId: null,
      editable: false,
    ));
  }

  // ---- playback and queue ------------------------------------------------------

  /// Shown only until the shell says where the sound comes out.
  static const _unknownOutput = 'This device';

  late final playbackValue = Value<Playback>(_idlePlayback);
  static const Playback _idlePlayback = (
    status: Status.idle,
    entryId: null,
    track: null,
    positionMs: 0,
    sampledAt: 0,
    durationMs: 0,
    volume: 100,
    outputRouteName: _unknownOutput,
    errorCode: null,
  );
  @override
  Read<Playback> get playback => playbackValue;

  QueueEntryDto? get currentEntry {
    final q = queueDto;
    if (q == null || q.current == null) return null;
    for (final e in q.entries) {
      if (e.entryId == q.current) return e;
    }
    return null;
  }

  void publishPlayback() {
    final e = currentEntry;
    playbackValue.set((
      status: status,
      entryId: e?.entryId.toString(),
      track: e == null ? null : view(e.track),
      positionMs: positionMs,
      sampledAt: sampledAt,
      durationMs: playerDurationMs ?? e?.track.durationMs?.toInt() ?? 0,
      volume: masterVolume.chosen,
      outputRouteName: outputs.current.available.single.name,
      errorCode: errorCode,
    ));
  }

  late final queueValue = Value<QueueView>(_emptyQueue);
  static const QueueView _emptyQueue = (
    revision: 0,
    entries: [],
    currentIndex: -1,
    repeat: (mode: RepeatMode.off, count: null),
    shuffle: Shuffle.off,
    endBehaviour: EndBehaviour.stop,
    playlistId: null,
    temporary: false,
    point: null,
    linkedPlaylists: [],
  );
  @override
  Read<QueueView> get queue => queueValue;

  int get revision => queueDto?.revision.toInt() ?? 0;

  void publishQueue() {
    final q = queueDto;
    if (q == null) return;
    queueValue.set((
      revision: q.revision.toInt(),
      entries: [
        for (final e in q.entries)
          (
            entryId: e.entryId.toString(),
            track: view(e.track),
            origin: switch (e.origin) {
              EntryOriginDto.manual => Origin.manual,
              EntryOriginDto.radio => Origin.radio,
              EntryOriginDto.linked => Origin.linked,
              EntryOriginDto.fallback => Origin.fallback,
            },
            pinned: e.pinned,
            recommendationReason: null,
          ),
      ],
      currentIndex: q.entries.indexWhere((e) => e.entryId == q.current),
      repeat: switch (q.repeat) {
        RepeatDto_Off() => (mode: RepeatMode.off, count: null),
        RepeatDto_One() => (mode: RepeatMode.one, count: null),
        RepeatDto_All() => (mode: RepeatMode.all, count: null),
        RepeatDto_Count(:final field0) => (
          mode: RepeatMode.count,
          count: field0,
        ),
      },
      shuffle: q.shuffled ? Shuffle.tracks : Shuffle.off,
      endBehaviour: switch (q.end) {
        EndBehaviourDto_Stop() => EndBehaviour.stop,
        EndBehaviourDto_Radio() => EndBehaviour.continueRadio,
        EndBehaviourDto_Fallback() => EndBehaviour.playFallbackPlaylist,
      },
      playlistId: switch (q.end) {
        EndBehaviourDto_Fallback(:final field0) => field0,
        _ => null,
      },
      temporary: q.temporary,
      point: switch (q.point) {
        null => null,
        QueuePointDto_StopAfter(:final field0) => (
          entryId: '$field0',
          kind: QueuePointKind.stopAfter,
        ),
        QueuePointDto_LoopTo(:final field0) => (
          entryId: '$field0',
          kind: QueuePointKind.loopTo,
        ),
      },
      linkedPlaylists: [
        for (final l in q.linked)
          (
            linkId: '${l.linkId}',
            playlistId: l.playlistId,
            title: l.title,
            artwork: l.artworkUrl == null ? null : UrlArt(l.artworkUrl!),
            trackCount: l.trackCount,
          ),
      ],
    ));
  }

  // ---- search --------------------------------------------------------------------

  late final searchValue = Value<SearchView>((
    query: '',
    kind: SearchKind.all,
    groups: const [],
    items: const [],
    sources: const [],
    loading: false,
    hasMore: false,
  ));
  @override
  Read<SearchView> get search => searchValue;
  late final recentSearchesValue = Value<List<String>>(const []);
  @override
  Read<List<String>> get recentSearches => recentSearchesValue;

  void publishSearch(SearchView s) => searchValue.set((
    query: s.query,
    kind: s.kind,
    groups: [
      for (final id in searchTrackIds)
        if (tracks[id] case final t?)
          (recordingId: id, primary: view(t), versions: const []),
    ],
    items: s.items,
    sources: s.sources,
    loading: s.loading,
    hasMore: s.hasMore,
  ));

  /// A home row item. Unlike search, songs are items too.
  MediaItem shelfItem(SearchItemDto i) => switch (i) {
    SearchItemDto_Track(field0: final t) => (
      kind: MediaKind.track,
      id: t.id,
      title: t.title,
      romanizedTitle: null,
      subtitle: t.artist,
      artwork: t.artworkUrl == null ? null : UrlArt(t.artworkUrl!),
      track: view(t),
    ),
    _ => mediaItem(i)!,
  };

  /// Shows the home rows. A source that failed keeps an empty row with its
  /// error, so the page can say why (offline, network blocked).
  void applyHome(HomeDto h) {
    remember([
      for (final s in h.shelves)
        for (final i in s.items)
          if (i case SearchItemDto_Track(field0: final t)) t,
    ]);
    _forgetTracks();
    homeValue.set([
      for (final s in h.shelves)
        (
          shelfId: s.id,
          kind: s.id.startsWith('me:') ? 'personal' : 'source',
          title: s.title,
          items: [for (final i in s.items) shelfItem(i)],
          loading: false,
          error: null,
        ),
      for (final f in h.failures)
        (
          shelfId: '${f.source}:unavailable',
          kind: 'source',
          title: sourceLabel(f.source),
          items: const <MediaItem>[],
          loading: false,
          error: codeOf(f.error),
        ),
    ]);
  }

  void setHomeLoading(bool loading) {
    homeValue.set([
      for (final s in homeValue.current)
        (
          shelfId: s.shelfId,
          kind: s.kind,
          title: s.title,
          items: s.items,
          loading: loading,
          error: s.error,
        ),
    ]);
  }

  static MediaItem? mediaItem(SearchItemDto i) => switch (i) {
    SearchItemDto_Track() => null,
    SearchItemDto_Album(
      :final id,
      :final title,
      :final artist,
      :final year,
      :final artworkUrl,
    ) =>
      (
        kind: MediaKind.album,
        id: id,
        title: title,
        romanizedTitle: null,
        subtitle: [
          artist,
          if (year != null) '$year',
        ].where((s) => s.isNotEmpty).join(' · '),
        artwork: artworkUrl == null ? null : UrlArt(artworkUrl),
        track: null,
      ),
    SearchItemDto_Artist(:final id, :final name, :final artworkUrl) => (
      kind: MediaKind.artist,
      id: id,
      title: name,
      romanizedTitle: null,
      subtitle: 'Artist',
      artwork: artworkUrl == null ? null : UrlArt(artworkUrl),
      track: null,
    ),
    SearchItemDto_Playlist(
      :final id,
      :final title,
      :final owner,
      :final artworkUrl,
    ) =>
      (
        kind: MediaKind.playlist,
        id: id,
        title: title,
        romanizedTitle: null,
        subtitle: owner ?? 'Playlist',
        artwork: artworkUrl == null ? null : UrlArt(artworkUrl),
        track: null,
      ),
  };

  SourceStatus sourceStatus(String source, BridgeError? error) {
    final code = error == null ? null : codeOf(error);
    final reason = switch (code) {
      ErrorCode.offline => SourceDownReason.offline,
      ErrorCode.rate_limited => SourceDownReason.rate_limited,
      ErrorCode.blocked_by_provider => SourceDownReason.blocked_by_provider,
      ErrorCode.extractor_outdated => SourceDownReason.extractor_outdated,
      ErrorCode.server_unreachable => SourceDownReason.server_unreachable,
      _ => null,
    };
    return (
      reason: reason,
      retryAfter: null,
      savedPlayable: true,
      localPlayable: true,
      navidromePlayable: true,
      source: sourceLabel(source),
      browsingUp: error == null,
      audioUp: reason == null,
      message: error?.message ?? '',
    );
  }

  /// Applies one round of search results (first page or "load more").
  /// Only [paged] results (songs) carry the next-page token; [extra] results
  /// (albums, artists) come in one page.
  void applySearch(
    List<SourceResultsDto> paged, {
    List<SourceResultsDto> extra = const [],
    required String query,
    required SearchKind kind,
    required bool append,
  }) {
    final ids = append ? [...searchTrackIds] : <String>[];
    final items = append ? [...searchValue.current.items] : <MediaItem>[];
    final statuses = <String, SourceStatus>{
      if (append)
        for (final s in searchValue.current.sources) s.source: s,
    };
    if (!append) searchCont.clear();
    for (final r in paged) {
      if (r.continuation case final c?) {
        searchCont[r.source] = c;
      } else {
        searchCont.remove(r.source);
      }
    }
    for (final r in [...paged, ...extra]) {
      // A source is down if any of its searches failed.
      final prev = statuses[sourceLabel(r.source)];
      if (r.error != null || prev == null || prev.browsingUp) {
        statuses[sourceLabel(r.source)] = sourceStatus(r.source, r.error);
      }
      for (final i in r.items) {
        if (i case SearchItemDto_Track(:final field0)) {
          remember([field0]);
          if (!ids.contains(field0.id)) ids.add(field0.id);
        } else if (mediaItem(i) case final m?) {
          if (!items.any((x) => x.kind == m.kind && x.id == m.id)) items.add(m);
        }
      }
    }
    searchTrackIds = List.unmodifiable(ids);
    _forgetTracks();
    sourcesValue.set(statuses.values.toList());
    publishSearch((
      query: query,
      kind: kind,
      groups: const [],
      items: items,
      sources: statuses.values.toList(),
      loading: false,
      hasMore: searchCont.isNotEmpty,
    ));
  }

  void setSearchLoading(String query, SearchKind kind) {
    final s = searchValue.current;
    final same = s.query == query && s.kind == kind;
    if (!same) searchTrackIds = const [];
    publishSearch((
      query: query,
      kind: kind,
      groups: const [],
      items: same ? s.items : const [],
      sources: s.sources,
      loading: true,
      hasMore: same && s.hasMore,
    ));
  }

  void rememberSearch(String query) {
    final recent = [
      query,
      ...recentSearchesValue.current.where((q) => q != query),
    ];
    recentSearchesValue.set(List.unmodifiable(recent.take(20)));
  }

  // ---- library and downloads ---------------------------------------------------

  late final libraryValue = Value<Library>((
    playlists: const [],
    folders: const [],
    listenLater: const [],
    tags: const [],
    likedSongs: const [],
    localFiles: const [],
    serverLibraries: const [],
  ));
  @override
  Read<Library> get library => libraryValue;

  void publishLibrary() {
    final l = libraryValue.current;
    libraryValue.set((
      playlists: playlists.views,
      folders: l.folders,
      listenLater: l.listenLater,
      tags: l.tags,
      likedSongs: [
        for (final id in liked)
          if (tracks[id] case final t?) view(t),
      ],
      localFiles: [
        for (final id in localTrackIds)
          if (tracks[id] case final t?) view(t),
      ],
      serverLibraries: l.serverLibraries,
    ));
    publishDownloads();
  }

  late final downloadsValue = Value<Downloads>((
    tiles: [
      (
        playlistId: offlineLibraryId,
        title: 'Offline Library',
        ready: 0,
        total: 0,
        items: const [],
      ),
    ],
    storageUsed: 0,
    storageLimit: 0,
  ));
  @override
  Read<Downloads> get downloads => downloadsValue;

  void publishDownloads() {
    final items = <DownloadItem>[
      for (final id in saved)
        if (tracks[id] case final t?)
          (
            track: view(t),
            state: OfflineState.ready,
            reason: null,
            pinReasons: (manual: true, playlistIds: const [], automatic: false),
          ),
    ];
    final d = downloadsValue.current;
    downloadsValue.set((
      tiles: [
        (
          playlistId: offlineLibraryId,
          title: 'Offline Library',
          ready: items.length,
          total: items.length,
          items: items,
        ),
      ],
      storageUsed: d.storageUsed,
      storageLimit: d.storageLimit,
    ));
  }

  late final sourcesValue = Value<List<SourceStatus>>(const []);
  @override
  Read<List<SourceStatus>> get sources => sourcesValue;

  late final noticesValue = Value<List<Notice>>(const []);
  @override
  Read<List<Notice>> get notices => noticesValue;

  late final uiPrefsValue = Value<Map<String, Object>>(const {});
  @override
  Read<Map<String, Object>> get uiPrefs => uiPrefsValue;

  late final blocksValue =
      Value<
        AvailabilityResult<
          List<({String blockId, String target, int createdAt})>
        >
      >(const Supported([]));
  @override
  Read<
    AvailabilityResult<List<({String blockId, String target, int createdAt})>>
  >
  get blocks => blocksValue;

  void publishBlocks() {
    blocksValue.set(
      Supported([
        for (final e in blocked.entries)
          (
            blockId: '${e.value}',
            target: e.key,
            createdAt: blockedAt[e.key] ?? 0,
          ),
      ]),
    );
    _publishBanned();
  }

  late final bannedValue = Value<List<BannedSong>>(const []);
  @override
  Read<List<BannedSong>> get bannedSongs => bannedValue;

  void _publishBanned() {
    final list = <BannedSong>[
      for (final MapEntry(key: id, value: blockId) in blocked.entries)
        (
          track: view(tracks[id] ?? _unknownTrack(id)),
          blockId: '$blockId',
          bannedAt: blockedAt[id] ?? 0,
        ),
    ];
    // Newest first; block IDs count up, for songs banned at the same moment.
    list.sort((a, b) {
      final at = b.bannedAt.compareTo(a.bannedAt);
      return at != 0
          ? at
          : blocked[b.track.trackId]! - blocked[a.track.trackId]!;
    });
    if (!listEquals(list, bannedValue.current)) {
      bannedValue.set(List.unmodifiable(list));
    }
  }

  /// Stands in until the details arrive, so the song can always be unbanned.
  static TrackDto _unknownTrack(String id) => TrackDto(
    id: id,
    title: 'Song details unavailable',
    artist: '',
    artists: const [],
    source: id.split(':').first,
  );

  /// Takes a song the listener turned down out of the home rows at once. The next load
  /// leaves out its other versions too. [rows] says which rows it leaves.
  void takeOffHome(String trackId, bool Function(String shelfId) rows) {
    bool gone(Shelf s, MediaItem i) =>
        i.kind == MediaKind.track && i.id == trackId && rows(s.shelfId);
    if (!homeValue.current.any((s) => s.items.any((i) => gone(s, i)))) return;
    homeValue.set([
      for (final s in homeValue.current)
        if (s.items.isEmpty || !s.items.every((i) => gone(s, i)))
          (
            shelfId: s.shelfId,
            kind: s.kind,
            title: s.title,
            items: [
              for (final i in s.items)
                if (!gone(s, i)) i,
            ],
            loading: s.loading,
            error: s.error,
          ),
    ]);
  }

  // ---- not built yet: empty but valid ------------------------------------------

  static Read<T> fixed<T>(T v) => Value<T>(v);
  static Read<AvailabilityResult<T>> later<T>() =>
      Value<AvailabilityResult<T>>(Unsupported<T>());

  @override
  Read<AvailabilityResult<Waveform>> waveform(String trackId) => later();
  @override
  late final Read<AvailabilityResult<WaveformDetail>> waveformDetail = later();

  /// The one output the system plays to. Choosing another is done in the system's own
  /// output switcher.
  late final outputsValue = Value<({List<Output> available, String selected})>((
    available: const [
      (id: 'device', name: _unknownOutput, kind: 'speaker', eqProfile: 'Flat'),
    ],
    selected: 'device',
  ));
  @override
  Read<({List<Output> available, String selected})> get outputs => outputsValue;

  // ---- headphone tuning ------------------------------------------------------------

  late final tuningValue = Value<Tuning>((
    mode: TuningMode.normal,
    enabled: false,
    comparing: false,
    current: null,
    savedModes: const [],
    test: null,
    lastTestApplied: null,
    hasTaste: false,
    speaker: false,
  ));
  @override
  Read<Tuning> get tuning => tuningValue;
  static const noTuningChoices = (
    query: '',
    results: <Headphone>[],
    guesses: <Headphone>[],
    suggestions: <HeadphoneSuggestion>[],
    loading: false,
  );
  late final tuningChoicesValue = Value<TuningChoices>(noTuningChoices);
  @override
  Read<TuningChoices> get tuningChoices => tuningChoicesValue;

  /// The shell found out where sound comes out: that output's tuning applies, and
  /// choices made for the previous one no longer do.
  void setOutput(({String id, String name, String kind}) o) {
    try {
      port.tuningSetOutput(o.id, o.name, o.kind);
    } on BridgeError catch (e) {
      noticeWarning('Headphone tuning unavailable: ${e.message}');
    }
    if (has('equalizer')) {
      try {
        port.eqSetOutput(o.id);
      } on BridgeError catch (e) {
        noticeWarning('Equalizer unavailable: ${e.message}');
      }
    }
    if (o.id != outputs.current.selected) {
      tuningChoicesValue.set(noTuningChoices);
    }
    outputsValue.set((
      available: [
        (
          id: o.id,
          name: o.name,
          kind: o.kind,
          eqProfile: eq.current.activeProfile,
        ),
      ],
      selected: o.id,
    ));
    unawaited(checkVolume.outputChanged());
    publishPlayback(); // The player names the output too.
  }

  // ---- equalizer -------------------------------------------------------------------

  late final eqValue = Value<Eq>((
    enabled: false,
    activeProfile: 'Flat',
    presetNames: const ['Flat'],
    bandGains: List.unmodifiable(List.filled(10, 0.0)),
    preampDb: 0,
    autoHeadroom: true,
    bypass: false,
    perOutputProfile: '',
    appliedPreampDb: 0,
    mayDistort: false,
    unsaved: false,
    response: const [],
  ));
  @override
  Read<Eq> get eq => eqValue;

  void onEq(EqDto e) {
    eqValue.set((
      enabled: e.enabled,
      activeProfile: e.profile,
      presetNames: List.unmodifiable(e.presets),
      bandGains: List.unmodifiable(e.gains),
      preampDb: e.preampDb,
      autoHeadroom: e.autoHeadroom,
      bypass: e.bypass,
      perOutputProfile: e.outputProfile ?? '',
      appliedPreampDb: e.appliedPreampDb,
      mayDistort: e.mayDistort,
      unsaved: e.unsaved,
      response: List.unmodifiable([
        for (final p in e.response) (hz: p.hz, db: p.db),
      ]),
    ));
    final o = outputs.current;
    if (o.available.any((x) => x.eqProfile != e.profile)) {
      outputsValue.set((
        available: [
          for (final x in o.available)
            (id: x.id, name: x.name, kind: x.kind, eqProfile: e.profile),
        ],
        selected: o.selected,
      ));
    }
  }

  late final hearingValue = Value<HearingCheck>((
    saved: false,
    enabled: false,
    step: null,
    steps: 0,
    beep: 0,
    progress: 0,
    playing: false,
    settingVolume: false,
    volumeChanged: false,
    phoneVolume: null,
    rightEar: false,
    helps: null,
    largeDifference: false,
    problem: null,
  ));
  @override
  Read<HearingCheck> get hearing => hearingValue;
  late final loudnessValue = Value<Loudness>((
    on: true,
    limitDb: 85,
    levelDb: null,
    weekShare: 0,
    warning: null,
  ));
  @override
  Read<Loudness> get loudness => loudnessValue;

  void onTuning(TuningDto t) {
    final checked = _hearing?.step != null;
    final tested = testing;
    tuningValue.set(tuningView(t));
    _hearing = t.hearing;
    _showHearing();
    // However it ended: finished, closed, or the headphones were taken off.
    if (checked && t.hearing.step == null) {
      setBeepPlaying(false);
      unawaited(beeps?.stop());
      unawaited(checkVolume.end());
    }
    if (tested && !testing) {
      unawaited(focus?.endTest());
    }
    loudnessValue.set((
      on: t.loudness.on_,
      limitDb: t.loudness.limitDb,
      levelDb: t.loudness.levelDb,
      weekShare: t.loudness.weekShare,
      warning: switch (t.loudness.warning) {
        null => null,
        LoudnessWarningDto.tooLoud => LoudnessWarning.tooLoud,
        LoudnessWarningDto.weekUsedUp => LoudnessWarning.weekUsedUp,
      },
    ));
  }

  /// The shell reports how loud the phone was set while music played.
  void onLoudness(double secs, double? volumeDb) {
    try {
      port.loudnessPlayed(secs, volumeDb);
    } on BridgeError catch (e) {
      noticeWarning('Loudness warnings unavailable: ${e.message}');
    }
  }

  /// What the engine last said about the hearing check, and what the app adds to it.
  HearingDto? _hearing;
  bool _beepPlaying = false;
  double? _phoneVolume;

  void _showHearing() {
    if (_hearing case final h?) {
      hearingValue.set(
        hearingView(h, playing: _beepPlaying, phoneVolume: _phoneVolume),
      );
    }
  }

  /// Asks the phone for quiet during a headphone test, and hears of calls and alarms.
  /// Null: not needed (desktop).
  AudioFocus? focus;

  /// A listening test or a hearing check is running.
  bool get testing =>
      hearing.current.step != null || tuning.current.test != null;

  final _testInterrupted = Value<bool>(false);
  @override
  Read<bool> get testInterrupted => _testInterrupted;

  void onTest({required bool interrupted}) {
    _testInterrupted.set(interrupted);
    if (interrupted) unawaited(commands.silenceBeep());
  }

  void setBeepPlaying(bool playing) {
    if (_beepPlaying == playing) return;
    _beepPlaying = playing;
    _showHearing();
  }

  late final checkVolume = CheckVolume(
    phoneVolume,
    file: checkVolumeFile,
    mute: () => masterVolume.setShare(Quieter.hearingCheck, 0),
    unmute: () => masterVolume.setShare(Quieter.hearingCheck, 1),
    onRead: (volume, {required moved}) {
      if (_phoneVolume != volume) {
        _phoneVolume = volume;
        _showHearing();
      }
      // Nothing found so far holds at another volume. While it is being set, the
      // engine takes no notice.
      if (moved && !hearing.current.settingVolume) {
        unawaited(commands.hearingVolumeChanged());
      }
    },
    onFailed: () => noticeWarning(
      "Couldn't put your phone's volume back. Check it before you play music.",
    ),
  );

  /// Music that starts during a hearing check ends it, and is heard once the phone's
  /// volume is back.
  void _endCheckForMusic(Status before) {
    if (checkVolume.running &&
        status == Status.playing &&
        before != Status.playing) {
      unawaited(commands.cancelHearingCheck(commandId: 'music'));
    }
  }

  static HearingCheck hearingView(
    HearingDto h, {
    bool playing = false,
    double? phoneVolume,
  }) => (
    saved: h.saved,
    enabled: h.enabled,
    step: h.step,
    steps: h.steps,
    beep: h.beep,
    progress: h.progress,
    playing: playing && h.step != null,
    settingVolume: h.settingVolume,
    volumeChanged: h.volumeChanged,
    phoneVolume: h.step == null ? null : phoneVolume,
    rightEar: h.rightEar,
    helps: h.lastHelps,
    largeDifference: h.largeDifference,
    problem: switch (h.problem) {
      null => null,
      HearingProblemDto.tooLoud => HearingProblem.tooLoud,
      HearingProblemDto.tooQuiet => HearingProblem.tooQuiet,
      HearingProblemDto.guessing => HearingProblem.guessing,
    },
  );

  static Tuning tuningView(TuningDto t) => (
    mode: _mode(t.mode),
    enabled: t.enabled,
    comparing: t.comparing,
    current: switch (t.current) {
      null => null,
      final c => (
        estimate: c.estimate,
        device: c.device,
        target: c.target,
        mine: c.mine,
        sources: c.sources,
        beforeDb: c.beforeDb,
        afterDb: c.afterDb,
        bassLimited: c.bassLimited,
      ),
    },
    savedModes: [for (final m in t.savedModes) _mode(m)],
    test: switch (t.test) {
      null => null,
      final x => (
        round: x.round,
        rounds: x.rounds,
        focus: switch (x.focus) {
          TuningFocusDto.bass => TuningFocus.bass,
          TuningFocusDto.voices => TuningFocus.voices,
          TuningFocusDto.treble => TuningFocus.treble,
          TuningFocusDto.warmth => TuningFocus.warmth,
          TuningFocusDto.finalCheck => TuningFocus.finalCheck,
        },
        side: x.sideB ? TuningSide.b : TuningSide.a,
      ),
    },
    lastTestApplied: t.lastTestApplied,
    hasTaste: t.hasTaste,
    speaker: t.speaker,
  );

  static TuningMode _mode(TuningModeDto m) => switch (m) {
    TuningModeDto.normal => TuningMode.normal,
    TuningModeDto.noiseCancelling => TuningMode.noiseCancelling,
    TuningModeDto.transparency => TuningMode.transparency,
  };

  static Headphone headphoneView(HeadphoneDto h) => (
    name: h.name,
    form: switch (h.form) {
      HeadphoneFormDto.inEar => HeadphoneForm.inEar,
      HeadphoneFormDto.earbud => HeadphoneForm.earbud,
      HeadphoneFormDto.overEar => HeadphoneForm.overEar,
    },
    source: h.source,
  );

  /// EQ is there when the build has it; the other effects aren't built yet.
  static ({
    double? crossfadeSeconds,
    bool gapless,
    bool normalisation,
    bool holdToPreview,
    Map<String, String?> effects,
  })
  _modes({required bool equalizer}) => (
    crossfadeSeconds: null,
    gapless: false,
    normalisation: false,
    holdToPreview: false,
    effects: Map.unmodifiable({
      'crossfade': 'unsupported',
      'Lift': 'unsupported',
      'Pulse': 'unsupported',
      'EQ': equalizer ? null : 'unsupported',
      'normalisation': 'unsupported',
    }),
  );
  late final playbackModesValue = Value(_modes(equalizer: false));
  @override
  Read<
    ({
      double? crossfadeSeconds,
      bool gapless,
      bool normalisation,
      bool holdToPreview,
      Map<String, String?> effects,
    })
  >
  get playbackModes => playbackModesValue;
  @override
  late final Read<List<LinkRule>> linkedTracks = fixed(const []);
  late final homeValue = Value<List<Shelf>>(const []);
  @override
  Read<List<Shelf>> get home => homeValue;

  /// The song IDs of a home row, in order, for playing the row from one of them.
  List<String>? homeShelfTrackIds(String shelfId) {
    for (final s in homeValue.current) {
      if (s.shelfId == shelfId) {
        return [
          for (final i in s.items)
            if (i.kind == MediaKind.track) i.id,
        ];
      }
    }
    return null;
  }

  late final tasteSetup = TasteSetup(this);
  @override
  Read<Taste> get taste => tasteSetup.value;

  late final playlists = Playlists(this);
  @override
  Read<Set<String>> get dislikedTracks => playlists.dislikedValue;

  late final momentMode = MomentMode(this);
  @override
  Read<Moment> get moment => momentMode.value;
  late final dataSaverControl = DataSaverControl(this);
  @override
  Read<DataSaver> get dataSaver => dataSaverControl.value;
  @override
  late final Read<List<Shelf>> explore = fixed(const []);
  @override
  Read<Artist?> artist(String artistId) => _artists.of(artistId);
  @override
  Read<Album?> album(String albumId) => _albums.of(albumId);
  @override
  Read<Playlist?> playlist(String playlistId) => _playlists.of(playlistId);
  @override
  Read<Details?> trackDetails(String trackId) {
    final v = _details.of(trackId);
    if (_detailsAsked.add(trackId)) unawaited(_loadDetails(trackId, v));
    return v;
  }

  /// The source's own data first, then credits from the song info finder when
  /// they arrive. A failure is retried the next time the details are read.
  Future<void> _loadDetails(String trackId, Value<Details?> v) async {
    try {
      final t = view(await port.track(trackId));
      v.set(detailsOf(t, null));
      v.set(detailsOf(t, await port.songCredits(trackId)));
    } on Object {
      _detailsAsked.remove(trackId);
    }
  }

  static Details detailsOf(TrackView t, CreditsDto? c) => (
    title: t.title,
    romanizedTitle: t.romanizedTitle,
    artists: [for (final a in t.artists) a.name],
    singers: List.unmodifiable(c?.singers ?? const <String>[]),
    composers: List.unmodifiable(c?.composers ?? const <String>[]),
    lyricists: List.unmodifiable(c?.lyricists ?? const <String>[]),
    album: t.album.title,
    year: c?.year,
    language: c?.language,
    genre: c?.genre,
    credits: List.unmodifiable(c?.credits ?? const <String>[]),
    versions: const [],
    sources: [t.sourceLabel],
    chosenVersion: t.versionLabel,
    trim: null,
    identityCorrection: null,
    playCount: 0,
    providerPopularity: null,
    offlineState: t.offlineState,
  );
  @override
  late final Read<({List<HistoryEvent> items, bool hasMore})> history = fixed((
    items: const [],
    hasMore: false,
  ));

  late final localFoldersValue = Value<List<LocalFolder>>(const []);
  @override
  Read<List<LocalFolder>> get localFolders => localFoldersValue;

  static LocalFolder folderView(LocalFolderDto f) => (
    folderId: f.folderId,
    displayLabel: f.displayLabel,
    trackCount: f.trackCount,
    lastScan: f.lastScanMs?.toInt(),
    scanning: f.scanning,
    progress: f.progress,
    errors: List.unmodifiable(f.errors),
  );
  @override
  Read<DownloadSettings> get downloadSettings => downloadSettingsValue;
  late final downloadSettingsValue = Value<DownloadSettings>((
    quality: Quality.best,
    wifiOnly: false,
    storageLimit: 0,
    extras: const {
      ExtraKind.artwork: true,
      ExtraKind.lyrics: true,
      ExtraKind.metadataAndCredits: true,
      ExtraKind.analysisAndWaveform: true,
      ExtraKind.offlineRadio: true,
      ExtraKind.artistAndAlbum: true,
    },
  ));
  @override
  late final Read<
    ({Map<String, int> totals, Map<String, List<String>> reasons})
  >
  storage = fixed((totals: const {}, reasons: const {}));
  @override
  late final Read<Settings> settings = fixed((
    scriptDisplay: 'original',
    translationLanguage: 'off',
    crashReports: false,
    scrobblingSummary: '',
    discordStatus: false,
    startupBehaviour: 'resume',
    language: 'system',
  ));
  @override
  Read<UpdateView> get appUpdate => appUpdateValue;
  late final appUpdateValue = Value<UpdateView>((
    currentVersion: 'test build',
    channel: 'stable',
    availableVersion: null,
    notes: null,
    state: 'unsupported',
    reason: null,
  ));

  /// Release updates; null until the shell attaches one (and in tests).
  Updater? updater;

  /// Uses [u] for the update commands, on the listener's saved channel.
  void attachUpdater(Updater u) {
    final saved = uiPrefs.current[updateChannelPref];
    if (saved == 'beta' || saved == 'stable') u.channel = saved as String;
    updater = u;
    appUpdateValue.set(u.view);
  }

  /// The UI preference that remembers the update channel.
  static const updateChannelPref = 'update.channel';
  @override
  late final Read<Map<String, Helper>> helpers = fixed(const {});
  @override
  late final Read<
    ({bool batteryOptimisation, bool notifications, bool localFiles})?
  >
  deviceHealth = fixed(null);

  /// Which features this build has. Internal: listeners never see this list.
  var enabled = const <String>{};
  bool has(String feature) => enabled.contains(feature);

  /// The features a listener may turn on or off themselves. Only lyrics so far;
  /// headphone tuning and loudness warnings have their own streams.
  late final featuresValue = Value<List<Feature>>(const []);
  @override
  Read<List<Feature>> get features => featuresValue;

  void publishFeatures() => featuresValue.set([
    if (has('lyrics'))
      (
        id: 'lyrics',
        name: 'Lyrics',
        on: port.lyricsEnabled(),
        milestone: 'M1',
        description: 'Show the words while a song plays.',
      ),
  ]);

  void setLyrics(bool on) {
    port.setLyricsEnabled(on);
    publishFeatures();
    _lyricsRound++;
    _lyricsAsked.clear();
    _lyricsFailed.clear();
    if (on) {
      _lyrics.ids.forEach(lyrics);
    } else {
      for (final v in _lyrics.values) {
        v.set(noLyrics);
      }
    }
  }

  @override
  late final Read<List<Plugin>> plugins = fixed(const []);
  @override
  Read<
    AvailabilityResult<
      ({
        RuleGroup rules,
        SmartOptions options,
        int lastRefreshed,
        Map<String, int> missingValues,
      })
    >
  >
  smartPlaylist(String playlistId) => later();
  @override
  late final Read<
    AvailabilityResult<
      ({
        List<TrackView> tracks,
        int count,
        int totalDuration,
        Map<String, int> missingValues,
      })
    >
  >
  smartPreview = later();
  @override
  Read<
    AvailabilityResult<
      ({
        String period,
        int minutes,
        int plays,
        List<TrackView> topTracks,
        List<String> artists,
        List<String> albums,
        List<String> languages,
        List<int> listeningByHour,
      })
    >
  >
  stats(String period) => later();
  @override
  late final Read<AvailabilityResult<List<Server>>> servers = later();
  @override
  late final Read<
    AvailabilityResult<
      List<
        ({
          String jobId,
          TrackView track,
          String server,
          String state,
          String? reason,
        })
      >
    >
  >
  serverJobs = later();
  @override
  late final Read<AvailabilityResult<List<ImportJob>>> historyImports = later();
  @override
  Read<
    AvailabilityResult<
      List<
        ({
          String rowId,
          String originalTitle,
          String artist,
          Map<String, double> candidates,
          String? chosen,
          bool skipped,
        })
      >
    >
  >
  importReview(String importId) => later();
  @override
  Read<AvailabilityResult<List<Passage>>> passages(String trackId) => later();
  @override
  late final Read<AvailabilityResult<Pulse>> pulse = later();
  @override
  late final Read<
    AvailabilityResult<
      ({
        bool enabled,
        double ceiling,
        double baselineReductionDb,
        double rampS,
        String? activeRegionId,
        String state,
      })
    >
  >
  lift = later();
  @override
  late final Read<
    AvailabilityResult<
      ({
        String mode,
        int targetSpm,
        String source,
        int? detectedSpm,
        String tempoMultiplier,
        double? bpm,
        double? matchQuality,
      })
    >
  >
  cadence = later();
  @override
  late final Read<
    AvailabilityResult<
      ({
        List<Schedule> schedules,
        String? runningSchedule,
        int currentStep,
        int remainingS,
      })
    >
  >
  intervals = later();
  @override
  late final Read<
    AvailabilityResult<
      List<
        ({
          String profileId,
          String headphoneName,
          String source,
          String licenceNote,
        })
      >
    >
  >
  autoEqResults = later();
  @override
  late final Read<
    AvailabilityResult<
      ({
        int familiarPercent,
        Map<String, bool> sources,
        bool learningPaused,
        int artistCooldown,
        int trackCooldown,
        bool targetRelaxed,
      })
    >
  >
  recommendation = later();
  @override
  late final Read<
    AvailabilityResult<
      List<
        ({String feedbackId, String kind, String target, String aspect, int at})
      >
    >
  >
  feedbackLog = later();
  @override
  late final Read<
    AvailabilityResult<
      ({
        Device thisDevice,
        List<Device> paired,
        List<
          ({
            String receiverId,
            String name,
            String kind,
            bool supported,
            String? reason,
          })
        >
        receivers,
      })
    >
  >
  devices = later();
  @override
  late final Read<
    AvailabilityResult<
      ({String state, String? code, int? expiresAt, String? reason})
    >
  >
  pairing = later();
  @override
  late final Read<
    AvailabilityResult<
      ({String handoffId, String target, String state, String? reason})
    >
  >
  handoff = later();
  @override
  late final Read<AvailabilityResult<String>> remoteTarget = later();
  @override
  late final Read<
    AvailabilityResult<
      ({
        int lastSync,
        int pending,
        int resolved,
        List<String> recent,
        bool historySync,
      })
    >
  >
  sync = later();
  @override
  late final Read<
    AvailabilityResult<Map<String, ({bool connected, bool on, int pending})>>
  >
  scrobbling = later();
  @override
  late final Read<
    AvailabilityResult<
      ({int? lastExport, String? label, String restoreState, String? reason})
    >
  >
  backups = later();
  late final diagnosticsValue =
      Value<AvailabilityResult<List<({bool pass, String detail})>>>(
        const Unsupported(),
      );
  @override
  Read<AvailabilityResult<List<({bool pass, String detail})>>>
  get diagnostics => diagnosticsValue;

  @override
  late final Read<AvailabilityResult<BlockedNetwork>> blockedNetwork =
      blockedNetworks?.state ??
      Value<AvailabilityResult<BlockedNetwork>>(const Unsupported());
  @override
  late final Read<PlaybackTrouble?> playbackTrouble =
      reporter?.trouble ?? fixed(null);
  @override
  late final Read<AvailabilityResult<DiagnosticReports>> reports =
      reporter?.reports ?? later();

  /// One line per recorded crash, newest first; one passing line when none.
  Future<List<CrashEntry>> refreshDiagnostics({bool details = false}) async {
    final read = crashEntries;
    final entries = read == null
        ? const <CrashEntry>[]
        : await read(details: details);
    final crashes = entries.where((e) => !e.expected);
    if (read == null && libraryProblem == null) return entries;
    diagnosticsValue.set(
      Supported(
        List.unmodifiable([
          if (libraryProblem case final p?)
            (
              pass: false,
              detail: 'Library couldn\'t be opened; changes aren\'t kept ($p)',
            ),
          ...crashes.isEmpty
              ? [(pass: true, detail: 'No crashes recorded')]
              : [
                  for (final e in crashes)
                    (
                      pass: false,
                      detail:
                          '${e.kind} · ${DateTime.fromMillisecondsSinceEpoch(e.timeMs).toLocal().toString().substring(0, 16)}',
                    ),
                ],
        ]),
      ),
    );
    return entries;
  }

  @override
  Read<List<Extra>> offlineExtras(String trackId) => fixed(const []);
  @override
  late final Read<ImportPreview?> importPreview = fixed(null);
  @override
  Read<Session> get session => sessionValue;
  late final sessionValue = Value<Session>(sessionView(69));
  static Session sessionView(int familiarPercent) => (
    privateMode: false,
    outsideRequests: const [],
    familiarPercent: familiarPercent,
    sleepTimerRemaining: null,
    sleepTimer: (mode: TimerMode.off, value: null, fadeOut: false),
  );
  @override
  Read<Connectivity> get connectivity => connectivityValue;
  late final connectivityValue = Value<Connectivity>((
    state: Connection.online,
    lastChange: 0,
  ));

  /// The shell reports the network. Unknown counts as online: nothing should be held back
  /// on a guess.
  void setConnection(bool? online) {
    final state = online == false ? Connection.offline : Connection.online;
    if (state == connectivityValue.current.state) return;
    connectivityValue.set((state: state, lastChange: _now()));
  }

  static const noLyrics = (
    plain: null,
    lines: <LyricLine>[],
    sourceLabel: '',
    offsetMs: 0,
  );

  /// Empty at first; filled when the engine finds the words (stored ones come back
  /// at once). A failed lookup is asked again on a later read, after a wait that
  /// grows with each failure (see [lyricsRetryBase]).
  @override
  Read<Lyrics> lyrics(String trackId) {
    final v = _lyrics.of(trackId);
    final failed = _lyricsFailed[trackId];
    if (failed != null && DateTime.now().isBefore(failed.retryAt)) return v;
    if (_lyricsAsked.add(trackId)) {
      final round = _lyricsRound;
      port
          .lyrics(trackId)
          .then(
            (d) {
              if (round != _lyricsRound) return;
              _lyricsFailed.remove(trackId);
              v.set(lyricsView(d));
            },
            onError: (Object _) {
              if (round != _lyricsRound) return;
              _lyricsAsked.remove(trackId);
              final count = (_lyricsFailed[trackId]?.count ?? 0) + 1;
              var wait = lyricsRetryBase * (1 << (count - 1).clamp(0, 16));
              if (wait > lyricsRetryMax) wait = lyricsRetryMax;
              _lyricsFailed[trackId] = (
                count: count,
                retryAt: DateTime.now().add(wait),
              );
            },
          );
    }
    return v;
  }

  static Lyrics lyricsView(LyricsDto d) => (
    plain: d.plain,
    lines: List.unmodifiable([
      for (final l in d.lines)
        (startMs: l.startMs, text: l.text, secondLine: null),
    ]),
    sourceLabel: d.sourceLabel,
    offsetMs: 0,
  );
}

/// Thrown by a shell's folder picker when the listener hasn't allowed the app
/// to read their music (Android). `addLocalFolder` answers `permission_needed`,
/// and the UI can offer `openSystemSetting('localFiles')`.
class MusicAccessDenied implements Exception {
  const MusicAccessDenied();
  @override
  String toString() => 'Allow access to music to add a folder.';
}
