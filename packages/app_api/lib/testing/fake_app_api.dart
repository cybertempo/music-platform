import 'dart:async';
import 'dart:math';

import '../app_api.dart';

class _Value<T> implements Read<T> {
  _Value(this.current);
  @override
  T current;
  final _controller = StreamController<T>.broadcast();
  @override
  Stream<T> get changes => _controller.stream;
  void emit(T value) {
    current = value;
    _controller.add(value);
  }

  void close() => _controller.close();
}

final class SampleArt implements ArtworkHandle {
  final int index;
  const SampleArt(this.index);
}

TrackView _song(
  int id,
  String title,
  String? roman,
  String artist,
  String album, [
  String version = 'Studio',
]) => (
  trackId: 't$id',
  title: title,
  romanizedTitle: roman,
  artists: [(artistId: 'a-$artist', name: artist, romanizedName: null)],
  album: (albumId: 'al-$album', title: album),
  artwork: SampleArt(const [2, 1, 6, 3, 4, 7, 5, 0][id % 8]),
  durationMs: 222000 - (id % 40) * 3700,
  sourceLabel: id == 2
      ? 'Local'
      : id == 38
      ? 'Navidrome'
      : 'Xendale Radio',
  versionLabel: version,
  availability: id == 7 ? Availability.unavailable : Availability.available,
  reason: id == 7 ? 'Release removed' : null,
  offlineState: id == 2 ? OfflineState.ready : null,
  liked: id == 1,
  inListenLater: false,
);
final samples = List<TrackView>.unmodifiable([
  _song(0, 'മഴ', 'Mazha', 'Mira Vale', 'Monsoon Radio'),
  _song(1, 'பச்சை', 'Pachai', 'Aadhi Venn', 'Evergreen'),
  _song(2, 'सवेरा', 'Savera', 'Nila Rue', 'Dawn'),
  _song(3, 'Golden Coast', null, 'Arun Loam', 'Sundaze'),
  _song(4, 'Velvet Sky', null, 'Ira Vell', 'After Hours'),
  _song(5, 'Sea Glass', null, 'The Indigo Loft', 'Blue Hour'),
  _song(6, 'മഴ', 'Mazha', 'Mira Vale', 'Live at Dawn', 'Live'),
  _song(7, 'Paper Boats', null, 'Arun Loam', 'Postcards', 'Cover'),
]);
const ack = Ack(),
    unsupported = Rejected(ErrorCode.unsupported),
    invalid = Rejected(ErrorCode.invalid);

class FakeAppApi implements AppApi {
  /// Expands the library and queue for viewport stress tests.
  FakeAppApi({this.catalogSize = 40, this.eqSupported = true})
    : assert(catalogSize >= 40);
  final int catalogSize;
  final bool eqSupported;
  late final _outputs = _value<({List<Output> available, String selected})>((
    available: <Output>[
      (id: 'speaker', name: 'This device', kind: 'speaker', eqProfile: 'Flat'),
      (
        id: 'bt',
        name: 'Studio headphones',
        kind: 'Bluetooth',
        eqProfile: 'Flat',
      ),
    ],
    selected: 'speaker',
  ));
  @override
  Read<({List<Output> available, String selected})> get outputs => _outputs;
  late final _playbackModes =
      _value<
        ({
          double? crossfadeSeconds,
          bool gapless,
          bool normalisation,
          bool holdToPreview,
          Map<String, String?> effects,
        })
      >((
        crossfadeSeconds: null,
        gapless: true,
        normalisation: false,
        holdToPreview: false,
        effects: <String, String?>{
          'crossfade': 'unsupported',
          'Lift': 'unsupported',
          'Pulse': 'unsupported',
          'EQ': eqSupported ? null : 'unsupported',
          'normalisation': null,
        },
      ));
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
  get playbackModes => _playbackModes;
  late final _linkedTracks = _value<List<LinkRule>>(<LinkRule>[]);
  @override
  Read<List<LinkRule>> get linkedTracks => _linkedTracks;
  late final _notices = _value<List<Notice>>(<Notice>[]);
  @override
  Read<List<Notice>> get notices => _notices;
  late final _home = _value<List<Shelf>>(_homeRows());
  List<Shelf> _homeRows() {
    final tracks = <MediaItem>[
      for (final t in samples.take(6))
        (
          kind: MediaKind.track,
          id: t.trackId,
          title: t.title,
          romanizedTitle: t.romanizedTitle,
          subtitle: t.artists.first.name,
          artwork: t.artwork,
          track: t,
        ),
    ];
    Shelf row(String id, String title, List<MediaItem> items) {
      final personal = id.startsWith('me:');
      final error = personal || sources.current.first.browsingUp
          ? null
          : _outage.reason;
      return (
        shelfId: id,
        kind: personal ? 'personal' : 'source',
        title: title,
        items: error == null ? items : <MediaItem>[],
        loading: false,
        error: error,
      );
    }

    return [
      row('me:recent', 'Recently played', tracks),
      row(
        'me:liked',
        'Liked songs',
        tracks.where((m) => m.track!.liked).toList(),
      ),
      row('ytmusic:top-songs', 'Top songs', tracks.reversed.toList()),
      row('ytmusic:trending', 'Trending', tracks.skip(2).toList()),
      row(
        'ytmusic:top-artists',
        'Top artists',
        samples.take(6).map(_artistItem).toList(),
      ),
      row(
        'ytmusic:chart-playlists',
        'Chart playlists',
        _other('', SearchKind.playlists),
      ),
      row(
        'ytmusic:new-releases',
        'New releases',
        samples.take(6).map(_albumItem).toList(),
      ),
    ];
  }

  @override
  Read<List<Shelf>> get home => _home;

  static const _languages = [
    ('en', 'English', 'English'),
    ('hi', 'Hindi', 'हिन्दी'),
    ('ml', 'Malayalam', 'മലയാളം'),
    ('ta', 'Tamil', 'தமிழ்'),
    ('ar', 'Arabic', 'العربية'),
    ('ko', 'Korean', '한국어'),
  ];
  late final _taste = _value<Taste>(_newTaste(TasteStatus.done));
  @override
  Read<Taste> get taste => _taste;

  /// For demos and tests: the first launch, before the setup was answered.
  void startTasteSetup() => _taste.emit(_newTaste(TasteStatus.needed));

  /// For tests: why artists can't be loaded, or null when they can.
  ErrorCode? tasteError;

  Taste _newTaste(TasteStatus status) => (
    status: status,
    languages: [
      for (final (code, name, native) in _languages)
        (code: code, name: name, nativeName: native, picked: false),
    ],
    query: '',
    artists: const [],
    pickedArtists: const [],
    loading: false,
    error: null,
  );

  void _setTaste({
    TasteStatus? status,
    List<TasteLanguage>? languages,
    String? query,
    List<TasteArtist>? artists,
    List<TasteArtist>? pickedArtists,
    ErrorCode? error,
  }) {
    final t = _taste.current;
    _taste.emit((
      status: status ?? t.status,
      languages: languages ?? t.languages,
      query: query ?? t.query,
      artists: artists ?? t.artists,
      pickedArtists: pickedArtists ?? t.pickedArtists,
      loading: false,
      error: error,
    ));
  }

  Reply _findTasteArtists(String query) {
    if (tasteError case final e?) {
      _setTaste(query: query, artists: const [], error: e);
      return Rejected(e);
    }
    final picked = {for (final a in _taste.current.pickedArtists) a.artistId};
    final found = <String, TasteArtist>{
      for (final t in samples)
        if (t.artists.first case final a
            when a.name.toLowerCase().contains(query.toLowerCase()))
          a.artistId: (
            artistId: a.artistId,
            name: a.name,
            artwork: t.artwork,
            picked: picked.contains(a.artistId),
          ),
    };
    _setTaste(query: query, artists: found.values.toList());
    return ack;
  }

  late final _moment = _value<Moment>(_newMoment(MomentStatus.off));
  @override
  Read<Moment> get moment => _moment;

  /// For tests: why a moment can't start, or null when it can.
  ErrorCode? momentError;

  void showMomentStatus(MomentStatus status) =>
      _moment.emit(_newMoment(status));

  bool get _following =>
      moment.current.status == MomentStatus.on && moment.current.text == null;

  void _pick(TrackView song) {
    if (!_following) return;
    final picks = [...moment.current.picks, song];
    _moment.emit(
      _newMoment(
        MomentStatus.on,
        picks: picks.length > 5 ? picks.sublist(picks.length - 5) : picks,
      ),
    );
  }

  Reply _playPick(TrackView song) {
    if (song.availability == Availability.unavailable)
      return const Rejected(ErrorCode.unavailable);
    if (!_available(song)) return _outage;
    _pick(song);
    _edit([
      _make(song),
      for (final t in samples.reversed)
        if (t.trackId != song.trackId &&
            _available(t) &&
            t.availability != Availability.unavailable)
          _make(t, Origin.radio),
    ], index: 0);
    return _play(0);
  }

  /// The queue from before the moment.
  List<TrackView> _beforeMoment = const [];

  Moment _newMoment(
    MomentStatus status, {
    String? text,
    bool loose = false,
    List<TrackView> picks = const [],
    List<String> preview = const [],
    ErrorCode? error,
  }) => (
    status: status,
    text: text,
    understood: text == null ? const [] : _understand(text),
    loose: loose,
    picks: picks,
    examples: const [
      'chill hip-hop',
      'celebration',
      'Indian celebration',
      'old songs for my parents',
    ],
    preview: preview,
    error: error,
  );

  /// The real app knows what words mean; here every longer word is a label.
  static List<String> _understand(String text) => [
    for (final w in text.split(RegExp('[ ,]+')))
      if (w.length > 3) '${w[0].toUpperCase()}${w.substring(1)}',
  ];

  /// For demos and tests: a moment whose songs are only close to its description.
  void showLooseMoment(String text) =>
      _moment.emit(_newMoment(MomentStatus.on, text: text, loose: true));

  /// Hold a start until a test delivers the reply or cancels it.
  Completer<Reply>? momentGate;
  Moment? _priorMoment;
  Future<Reply> _startMoment(Moment started, List<TrackView> songs) async {
    final gate = momentGate;
    ErrorCode? error = momentError;
    if (gate != null) {
      final prior = moment.current;
      _priorMoment = prior;
      showMomentStatus(MomentStatus.starting);
      final result = await gate.future;
      if (momentGate != gate) return const Rejected(ErrorCode.cancelled);
      momentGate = null;
      _priorMoment = null;
      _moment.emit(prior);
      if (result is Rejected) error = result.reason;
    }
    if (error case final e?) {
      final m = moment.current;
      _moment.emit((
        status: m.status,
        text: m.text,
        understood: m.understood,
        loose: m.loose,
        picks: m.picks,
        examples: m.examples,
        preview: m.preview,
        error: e,
      ));
      return Rejected(e);
    }
    if (moment.current.status == MomentStatus.off) {
      _beforeMoment = [for (final e in queue.current.entries) e.track];
    }
    _forgetMomentDislikes();
    _moment.emit(started);
    if (songs.isEmpty) return ack;
    if (started.text == null &&
        started.picks.length == 1 &&
        playback.current.track?.trackId == songs.first.trackId &&
        playback.current.status == Status.playing) {
      final q = queue.current;
      if (q.currentIndex >= 0) {
        _edit([
          q.entries[q.currentIndex],
          for (final t in songs.skip(1)) _make(t, Origin.radio),
        ], index: 0);
        return ack;
      }
    }
    _edit([for (final t in songs) _make(t)]);
    return _play(0);
  }

  late final _explore = _value<List<Shelf>>(home.current);
  @override
  Read<List<Shelf>> get explore => _explore;
  late final _recentSearches = _value<List<String>>(<String>[]);
  @override
  Read<List<String>> get recentSearches => _recentSearches;
  MediaItem _albumItem(TrackView t) => (
    kind: MediaKind.album,
    id: t.album.albumId!,
    title: t.album.title,
    romanizedTitle: null,
    subtitle: '2026',
    artwork: t.artwork,
    track: null,
  );
  MediaItem _artistItem(TrackView t) => (
    kind: MediaKind.artist,
    id: t.artists.first.artistId,
    title: t.artists.first.name,
    romanizedTitle: t.artists.first.romanizedName,
    subtitle: 'Artist',
    artwork: t.artwork,
    track: null,
  );
  final _artist = <String, _Value<Artist?>>{};
  @override
  Read<Artist?> artist(String artistId) => _artist.putIfAbsent(artistId, () {
    final tracks = _catalog
        .where((t) => t.artists.any((a) => a.artistId == artistId))
        .toList();
    final a = tracks.firstOrNull?.artists.firstWhere(
      (a) => a.artistId == artistId,
    );
    return _value<Artist?>(
      a == null
          ? null
          : (
              name: a.name,
              romanizedName: a.romanizedName,
              artwork: tracks.first.artwork,
              topTracks: tracks.take(3).toList(),
              albums: {
                for (final t in tracks)
                  if (t.album.albumId != null &&
                      t.album.albumId != _catalog[8].album.albumId)
                    t.album.albumId!: _albumItem(t),
              }.values.toList(),
              singles: [],
              appearsOn: [
                if (artistId == samples.first.artists.first.artistId)
                  _albumItem(_catalog[8]),
              ],
              relatedArtists: [
                _artistItem(
                  samples.firstWhere(
                    (t) => t.artists.first.artistId != artistId,
                  ),
                ),
              ],
              blocked: false,
            ),
    );
  });
  final _album = <String, _Value<Album?>>{};
  @override
  Read<Album?> album(String albumId) => _album.putIfAbsent(albumId, () {
    final tracks = _catalog.where((t) => t.album.albumId == albumId).toList();
    return _value<Album?>(
      tracks.isEmpty
          ? null
          : (
              title: tracks.first.album.title,
              artists: tracks
                  .expand((t) => t.artists.map((a) => a.name))
                  .toSet()
                  .toList(),
              year: 2026,
              filmYear: null,
              artwork: tracks.first.artwork,
              tracks: tracks,
              totalDuration: tracks.fold<int>(
                0,
                (sum, t) => sum + t.durationMs,
              ),
              offlineState: null,
            ),
    );
  });
  final _playlist = <String, _Value<Playlist?>>{};
  @override
  Read<Playlist?> playlist(String playlistId) => _playlist.putIfAbsent(
    playlistId,
    () => _value<Playlist?>(
      library.current.playlists
          .where((p) => p.playlistId == playlistId)
          .firstOrNull,
    ),
  );
  void publishDetails(String trackId, Details? details) {
    _trackDetails
        .putIfAbsent(trackId, () => _value<Details?>(null))
        .emit(details);
  }

  final _trackDetails = <String, _Value<Details?>>{};
  @override
  Read<Details?> trackDetails(String trackId) => _trackDetails.putIfAbsent(
    trackId,
    () => _value<Details?>(_details(trackId)),
  );
  late final _history = _value<({List<HistoryEvent> items, bool hasMore})>((
    items: <HistoryEvent>[],
    hasMore: false,
  ));
  @override
  Read<({List<HistoryEvent> items, bool hasMore})> get history => _history;
  void setLocalFolders(List<LocalFolder> folders) =>
      _localFolders.emit(List.unmodifiable(folders));
  Reply folderPickerResult = ack;
  String? openedSetting;
  String? rescannedFolder;
  late final _localFolders = _value<List<LocalFolder>>(<LocalFolder>[]);
  @override
  Read<List<LocalFolder>> get localFolders => _localFolders;
  late final _downloadSettings = _value<DownloadSettings>((
    quality: Quality.best,
    wifiOnly: true,
    storageLimit: 20000000000,
    extras: {for (final kind in ExtraKind.values) kind: true},
  ));
  @override
  Read<DownloadSettings> get downloadSettings => _downloadSettings;
  late final _dataSaver = _value<DataSaver>((
    available: true,
    mode: DataSaverMode.off,
    active: false,
    knowsConnection: true,
  ));
  @override
  Read<DataSaver> get dataSaver => _dataSaver;

  bool _onMobileData = false;

  /// For demos and tests: the device moves to mobile data or back to Wi-Fi.
  void setOnMobileData(bool on) {
    _onMobileData = on;
    _emitDataSaver(dataSaver.current.mode);
  }

  void _emitDataSaver(DataSaverMode mode) => _dataSaver.emit((
    available: true,
    mode: mode,
    active: switch (mode) {
      DataSaverMode.off => false,
      DataSaverMode.mobileData => _onMobileData,
      DataSaverMode.always => true,
    },
    knowsConnection: true,
  ));
  late final _storage =
      _value<({Map<String, int> totals, Map<String, List<String>> reasons})>((
        totals: <String, int>{},
        reasons: <String, List<String>>{},
      ));
  @override
  Read<({Map<String, int> totals, Map<String, List<String>> reasons})>
  get storage => _storage;
  late final _settings = _value<Settings>((
    scriptDisplay: 'original + romanized',
    translationLanguage: 'en',
    crashReports: false,
    scrobblingSummary: 'Off',
    discordStatus: false,
    startupBehaviour: 'Resume',
    language: 'en',
  ));
  @override
  Read<Settings> get settings => _settings;
  void setAppUpdate(
    String state, {
    String? channel,
    String? version,
    String? notes,
    String? reason,
  }) {
    final u = appUpdate.current;
    _appUpdate.emit((
      currentVersion: u.currentVersion,
      channel: channel ?? u.channel,
      availableVersion: version,
      notes: notes,
      state: state,
      reason: reason,
    ));
  }

  int updateChecks = 0,
      updateOpens = 0,
      diagnosticRuns = 0,
      diagnosticExports = 0;
  Reply diagnosticExportResult = ack;
  void setCrashes(List<String> crashes) {
    _diagnostics.emit(
      Supported([
        if (crashes.isEmpty) (pass: true, detail: 'No crashes recorded'),
        for (final crash in crashes) (pass: false, detail: crash),
      ]),
    );
  }

  late final _appUpdate =
      _value<
        ({
          String currentVersion,
          String channel,
          String? availableVersion,
          String? notes,
          String state,
          String? reason,
        })
      >((
        currentVersion: '0.1.0',
        channel: 'beta',
        availableVersion: null,
        notes: null,
        state: 'up_to_date',
        reason: null,
      ));
  @override
  Read<
    ({
      String currentVersion,
      String channel,
      String? availableVersion,
      String? notes,
      String state,
      String? reason,
    })
  >
  get appUpdate => _appUpdate;
  late final _helpers = _value<Map<String, Helper>>(<String, Helper>{});
  @override
  Read<Map<String, Helper>> get helpers => _helpers;
  late final _deviceHealth =
      _value<
        ({bool batteryOptimisation, bool notifications, bool localFiles})?
      >(null);
  @override
  Read<({bool batteryOptimisation, bool notifications, bool localFiles})?>
  get deviceHealth => _deviceHealth;
  late final _features = _value<List<Feature>>([
    (
      id: 'lyrics',
      name: 'Lyrics',
      on: true,
      milestone: 'M1',
      description: 'Show the words while a song plays',
    ),
  ]);
  void setFeatures(List<Feature> features) =>
      _features.emit(List.unmodifiable(features));
  @override
  Read<List<Feature>> get features => _features;
  late final _plugins = _value<List<Plugin>>(<Plugin>[]);
  @override
  Read<List<Plugin>> get plugins => _plugins;
  late final _uiPrefs = _value<Map<String, Object>>(<String, Object>{});
  @override
  Read<Map<String, Object>> get uiPrefs => _uiPrefs;
  final _smartPlaylist =
      <
        String,
        _Value<
          AvailabilityResult<
            ({
              RuleGroup rules,
              SmartOptions options,
              int lastRefreshed,
              Map<String, int> missingValues,
            })
          >
        >
      >{};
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
  smartPlaylist(String playlistId) => _smartPlaylist.putIfAbsent(
    playlistId,
    () =>
        _value<
          AvailabilityResult<
            ({
              RuleGroup rules,
              SmartOptions options,
              int lastRefreshed,
              Map<String, int> missingValues,
            })
          >
        >(
          const Unsupported<
            ({
              RuleGroup rules,
              SmartOptions options,
              int lastRefreshed,
              Map<String, int> missingValues,
            })
          >(),
        ),
  );
  late final _smartPreview =
      _value<
        AvailabilityResult<
          ({
            List<TrackView> tracks,
            int count,
            int totalDuration,
            Map<String, int> missingValues,
          })
        >
      >(
        const Unsupported<
          ({
            List<TrackView> tracks,
            int count,
            int totalDuration,
            Map<String, int> missingValues,
          })
        >(),
      );
  @override
  Read<
    AvailabilityResult<
      ({
        List<TrackView> tracks,
        int count,
        int totalDuration,
        Map<String, int> missingValues,
      })
    >
  >
  get smartPreview => _smartPreview;
  final _stats =
      <
        String,
        _Value<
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
      >{};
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
  stats(String period) => _stats.putIfAbsent(
    period,
    () =>
        _value<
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
        >(
          const Unsupported<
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
          >(),
        ),
  );
  late final _servers = _value<AvailabilityResult<List<Server>>>(
    const Unsupported<List<Server>>(),
  );
  @override
  Read<AvailabilityResult<List<Server>>> get servers => _servers;
  late final _serverJobs =
      _value<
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
      >(
        const Unsupported<
          List<
            ({
              String jobId,
              TrackView track,
              String server,
              String state,
              String? reason,
            })
          >
        >(),
      );
  @override
  Read<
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
  get serverJobs => _serverJobs;
  late final _historyImports = _value<AvailabilityResult<List<ImportJob>>>(
    const Unsupported<List<ImportJob>>(),
  );
  @override
  Read<AvailabilityResult<List<ImportJob>>> get historyImports =>
      _historyImports;
  final _importReview =
      <
        String,
        _Value<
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
      >{};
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
  importReview(String importId) => _importReview.putIfAbsent(
    importId,
    () =>
        _value<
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
        >(
          const Unsupported<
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
          >(),
        ),
  );
  final _passages = <String, _Value<AvailabilityResult<List<Passage>>>>{};
  @override
  Read<AvailabilityResult<List<Passage>>> passages(String trackId) =>
      _passages.putIfAbsent(
        trackId,
        () => _value<AvailabilityResult<List<Passage>>>(
          const Unsupported<List<Passage>>(),
        ),
      );
  late final _pulse = _value<AvailabilityResult<Pulse>>(
    const Unsupported<Pulse>(),
  );
  @override
  Read<AvailabilityResult<Pulse>> get pulse => _pulse;
  late final _lift =
      _value<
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
      >(
        const Unsupported<
          ({
            bool enabled,
            double ceiling,
            double baselineReductionDb,
            double rampS,
            String? activeRegionId,
            String state,
          })
        >(),
      );
  @override
  Read<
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
  get lift => _lift;
  late final _cadence =
      _value<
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
      >(
        const Unsupported<
          ({
            String mode,
            int targetSpm,
            String source,
            int? detectedSpm,
            String tempoMultiplier,
            double? bpm,
            double? matchQuality,
          })
        >(),
      );
  @override
  Read<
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
  get cadence => _cadence;
  late final _intervals =
      _value<
        AvailabilityResult<
          ({
            List<Schedule> schedules,
            String? runningSchedule,
            int currentStep,
            int remainingS,
          })
        >
      >(
        const Unsupported<
          ({
            List<Schedule> schedules,
            String? runningSchedule,
            int currentStep,
            int remainingS,
          })
        >(),
      );
  @override
  Read<
    AvailabilityResult<
      ({
        List<Schedule> schedules,
        String? runningSchedule,
        int currentStep,
        int remainingS,
      })
    >
  >
  get intervals => _intervals;
  late final _autoEqResults =
      _value<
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
      >(
        const Unsupported<
          List<
            ({
              String profileId,
              String headphoneName,
              String source,
              String licenceNote,
            })
          >
        >(),
      );
  @override
  Read<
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
  get autoEqResults => _autoEqResults;
  late final _recommendation =
      _value<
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
      >(
        const Unsupported<
          ({
            int familiarPercent,
            Map<String, bool> sources,
            bool learningPaused,
            int artistCooldown,
            int trackCooldown,
            bool targetRelaxed,
          })
        >(),
      );
  @override
  Read<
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
  get recommendation => _recommendation;
  late final _blocks =
      _value<
        AvailabilityResult<
          List<({String blockId, String target, int createdAt})>
        >
      >(const Supported([]));
  @override
  Read<
    AvailabilityResult<List<({String blockId, String target, int createdAt})>>
  >
  get blocks => _blocks;
  late final _feedbackLog =
      _value<
        AvailabilityResult<
          List<
            ({
              String feedbackId,
              String kind,
              String target,
              String aspect,
              int at,
            })
          >
        >
      >(
        const Unsupported<
          List<
            ({
              String feedbackId,
              String kind,
              String target,
              String aspect,
              int at,
            })
          >
        >(),
      );
  @override
  Read<
    AvailabilityResult<
      List<
        ({String feedbackId, String kind, String target, String aspect, int at})
      >
    >
  >
  get feedbackLog => _feedbackLog;
  late final _devices =
      _value<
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
      >(
        const Unsupported<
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
        >(),
      );
  @override
  Read<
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
  get devices => _devices;
  late final _pairing =
      _value<
        AvailabilityResult<
          ({String state, String? code, int? expiresAt, String? reason})
        >
      >(
        const Unsupported<
          ({String state, String? code, int? expiresAt, String? reason})
        >(),
      );
  @override
  Read<
    AvailabilityResult<
      ({String state, String? code, int? expiresAt, String? reason})
    >
  >
  get pairing => _pairing;
  late final _handoff =
      _value<
        AvailabilityResult<
          ({String handoffId, String target, String state, String? reason})
        >
      >(
        const Unsupported<
          ({String handoffId, String target, String state, String? reason})
        >(),
      );
  @override
  Read<
    AvailabilityResult<
      ({String handoffId, String target, String state, String? reason})
    >
  >
  get handoff => _handoff;
  late final _remoteTarget = _value<AvailabilityResult<String>>(
    const Unsupported<String>(),
  );
  @override
  Read<AvailabilityResult<String>> get remoteTarget => _remoteTarget;
  late final _sync =
      _value<
        AvailabilityResult<
          ({
            int lastSync,
            int pending,
            int resolved,
            List<String> recent,
            bool historySync,
          })
        >
      >(
        const Unsupported<
          ({
            int lastSync,
            int pending,
            int resolved,
            List<String> recent,
            bool historySync,
          })
        >(),
      );
  @override
  Read<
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
  get sync => _sync;
  late final _scrobbling =
      _value<
        AvailabilityResult<
          Map<String, ({bool connected, bool on, int pending})>
        >
      >(
        const Unsupported<
          Map<String, ({bool connected, bool on, int pending})>
        >(),
      );
  @override
  Read<
    AvailabilityResult<Map<String, ({bool connected, bool on, int pending})>>
  >
  get scrobbling => _scrobbling;
  late final _backups =
      _value<
        AvailabilityResult<
          ({
            int? lastExport,
            String? label,
            String restoreState,
            String? reason,
          })
        >
      >(
        const Unsupported<
          ({
            int? lastExport,
            String? label,
            String restoreState,
            String? reason,
          })
        >(),
      );
  @override
  Read<
    AvailabilityResult<
      ({int? lastExport, String? label, String restoreState, String? reason})
    >
  >
  get backups => _backups;
  late final _diagnostics =
      _value<AvailabilityResult<List<({bool pass, String detail})>>>(
        const Unsupported<List<({bool pass, String detail})>>(),
      );
  @override
  Read<AvailabilityResult<List<({bool pass, String detail})>>>
  get diagnostics => _diagnostics;
  Details? _details(String id) {
    final t = samples.where((t) => t.trackId == id).firstOrNull;
    if (t == null) return null;
    return (
      title: t.title,
      romanizedTitle: t.romanizedTitle,
      artists: t.artists.map((a) => a.name).toList(),
      singers: t.artists.map((a) => a.name).toList(),
      composers: ['Nila Rue'],
      lyricists: ['Arun Loam'],
      album: t.album.title,
      year: null,
      language: null,
      genre: null,
      credits: ['Writer · Ira Vell', 'Producer · Mira Vale'],
      versions: samples.where((s) => s.title == t.title).toList(),
      sources: [t.sourceLabel],
      chosenVersion: id,
      trim: null,
      identityCorrection: null,
      playCount: 0,
      providerPopularity: null,
      offlineState: t.offlineState,
    );
  }

  final _closers = <void Function()>[];
  _Value<T> _value<T>(T v) {
    final cell = _Value(v);
    _closers.add(cell.close);
    return cell;
  }

  late final _playback = _value<Playback>((
    status: Status.paused,
    track: samples.first,
    entryId: 'e0',
    positionMs: 42000,
    sampledAt: DateTime.now().millisecondsSinceEpoch,
    durationMs: samples.first.durationMs,
    volume: 65,
    outputRouteName: 'This device',
    errorCode: null,
  ));
  @override
  Read<Playback> get playback => _playback;
  int _entry = 0;
  Entry _make(TrackView t, [Origin origin = Origin.manual]) => (
    entryId: 'e${_entry++}',
    track: t,
    origin: origin,
    pinned: false,
    recommendationReason: null,
  );
  late final _queue = _value<QueueView>((
    revision: 0,
    entries: List.unmodifiable([
      for (final i in [0, 1, 2, 3, 4, 5])
        _make(samples[i], i < 3 ? Origin.manual : Origin.radio),
      if (catalogSize > 40)
        for (final t in _catalog.skip(6)) _make(t),
    ]),
    currentIndex: 0,
    repeat: (mode: RepeatMode.off, count: null),
    shuffle: Shuffle.off,
    playlistId: null,
    temporary: false,
    endBehaviour: EndBehaviour.continueRadio,
    point: null,
    linkedPlaylists: const [],
    groups: const [],
  ));
  @override
  Read<QueueView> get queue => _queue;
  late final _wave = _value<AvailabilityResult<Waveform>>(
    const Unsupported<Waveform>(),
  );
  @override
  Read<AvailabilityResult<Waveform>> waveform(String trackId) => _wave;
  late final _detail = _value<AvailabilityResult<WaveformDetail>>(
    const Unsupported<WaveformDetail>(),
  );
  @override
  Read<AvailabilityResult<WaveformDetail>> get waveformDetail => _detail;

  late final _sources = _value<List<SourceStatus>>([
    (
      source: 'Xendale Radio',
      reason: null,
      retryAfter: null,
      savedPlayable: true,
      localPlayable: true,
      navidromePlayable: true,
      browsingUp: true,
      audioUp: true,
      message: 'Available',
    ),
  ]);
  @override
  Read<List<SourceStatus>> get sources => _sources;
  late final _search = _value<SearchView>(_page('', SearchKind.all));
  @override
  Read<SearchView> get search => _search;
  late final _session = _value<Session>((
    privateMode: false,
    outsideRequests: <String>[],
    sleepTimer: (mode: TimerMode.off, value: null, fadeOut: false),
    familiarPercent: 69,
    sleepTimerRemaining: null,
  ));
  @override
  Read<Session> get session => _session;
  late final _net = _value<Connectivity>((
    state: Connection.online,
    lastChange: DateTime.now().millisecondsSinceEpoch,
  ));
  @override
  Read<Connectivity> get connectivity => _net;
  late final _catalog = [
    ...samples,
    for (int i = 8; i < catalogSize; i++)
      _song(
        i,
        '${const ['Moonlit', 'Autumn', 'Silent', 'Coastal'][(i ~/ 10) % 4]} ${const ['Rain', 'Air', 'Hills', 'Garden', 'Shores', 'Sun', 'Moon', 'Forest', 'Wind', 'River'][i % 10]}',
        null,
        'Mira Vale',
        'Fields',
      ),
  ];
  int _serial = 0;
  Playlist makeList(
    String name,
    List<TrackView> tracks, {
    String? id,
    String owner = 'you',
    bool editable = true,
  }) => (
    playlistId: id ?? 'p${_serial++}',
    revision: 0,
    title: name,
    description: '',
    artwork: tracks.firstOrNull?.artwork,
    owner: owner,
    entries: [for (final t in tracks) (entryId: 'pe${_serial++}', track: t)],
    totalDuration: tracks.fold<int>(0, (n, t) => n + t.durationMs),
    offlineState: null,
    smart: false,
    folderId: null,
    groups: const [],
    editable: editable,
  );
  late final _library = _value<Library>((
    playlists: [
      makeList('Night drives', _catalog, id: 'drive'),
      makeList('Slow mornings', samples.take(3).toList(), id: 'slow'),
    ],
    folders: [],
    likedSongs: [samples[1]],
    localFiles: [samples[2]],
    serverLibraries: [],
    listenLater: [],
    tags: [],
  ));
  @override
  Read<Library> get library => _library;
  late final _disliked = _value<Set<String>>(const {});

  /// Disliked in the moment that is on, which counts only there.
  final _momentDislikes = <String>{};
  void _forgetMomentDislikes() {
    if (_momentDislikes.isEmpty) return;
    _disliked.emit(dislikedTracks.current.difference(_momentDislikes));
    _momentDislikes.clear();
  }

  @override
  Read<Set<String>> get dislikedTracks => _disliked;

  /// The blocked songs, by track ID, with when it happened.
  final _blockedTracks = <String, int>{};
  void _showBlocks() {
    _blocks.emit(
      Supported([
        for (final MapEntry(:key, :value) in _blockedTracks.entries)
          (blockId: 'block-$key', target: key, createdAt: value),
      ]),
    );
    _showBanned();
  }

  late final _banned = _value<List<BannedSong>>(const []);
  @override
  Read<List<BannedSong>> get bannedSongs => _banned;
  void _showBanned() => _banned.emit([
    // Kept in the order they were banned.
    for (final MapEntry(:key, :value)
        in _blockedTracks.entries.toList().reversed)
      if (_catalog.where((t) => t.trackId == key).firstOrNull case final t?)
        (track: t, blockId: 'block-$key', bannedAt: value),
  ]);

  /// Home rows without a song the listener banned or disliked.
  void _takeOffHome(String trackId, bool Function(String shelfId) rows) {
    bool gone(Shelf s, MediaItem i) =>
        i.track?.trackId == trackId && rows(s.shelfId);
    _home.emit([
      for (final s in home.current)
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

  final _deleted = <String, Playlist>{};
  final _pinned = {'drive'};
  final _manual = {'t2'};
  final _missing = {'t7', 't39'};
  late final _downloads = _value<Downloads>(_tiles());
  @override
  Read<Downloads> get downloads => _downloads;
  late final _preview = _value<ImportPreview?>(null);
  @override
  Read<ImportPreview?> get importPreview => _preview;
  Completer<Reply>? seekGate;
  void samplePosition(int ms) => _state(Status.paused, ms: ms);
  bool deferSeek = false;
  int? pendingSeek;
  void flushSeek() {
    deferSeek = false;
    final ms = pendingSeek;
    if (ms != null) {
      pendingSeek = null;
      _state(Status.paused, ms: ms);
    }
  }

  /// Shows a changed song on every page that lists it, as the real app does.
  void _showChanged(TrackView t) {
    TrackView swap(TrackView x) => x.trackId == t.trackId ? t : x;
    Playlist list(Playlist p) => (
      playlistId: p.playlistId,
      revision: p.revision,
      title: p.title,
      description: p.description,
      artwork: p.artwork,
      owner: p.owner,
      entries: [
        for (final e in p.entries) (entryId: e.entryId, track: swap(e.track)),
      ],
      totalDuration: p.totalDuration,
      offlineState: p.offlineState,
      smart: p.smart,
      folderId: p.folderId,
      groups: p.groups,
      editable: p.editable,
    );
    for (final v in _album.values) {
      if (v.current case final a?)
        v.emit((
          title: a.title,
          artists: a.artists,
          year: a.year,
          filmYear: a.filmYear,
          artwork: a.artwork,
          tracks: a.tracks.map(swap).toList(),
          totalDuration: a.totalDuration,
          offlineState: a.offlineState,
        ));
    }
    for (final v in _artist.values) {
      if (v.current case final a?)
        v.emit((
          name: a.name,
          romanizedName: a.romanizedName,
          artwork: a.artwork,
          topTracks: a.topTracks.map(swap).toList(),
          albums: a.albums,
          singles: a.singles.map(swap).toList(),
          appearsOn: a.appearsOn,
          relatedArtists: a.relatedArtists,
          blocked: a.blocked,
        ));
    }
    for (final v in _playlist.values) {
      if (v.current case final p?) v.emit(list(p));
    }
    final l = library.current;
    _library.emit((
      playlists: l.playlists.map(list).toList(),
      folders: l.folders,
      likedSongs: l.likedSongs,
      localFiles: l.localFiles.map(swap).toList(),
      serverLibraries: l.serverLibraries,
      listenLater: l.listenLater.map(swap).toList(),
      tags: l.tags,
    ));
    _home.emit([
      for (final s in home.current)
        (
          shelfId: s.shelfId,
          kind: s.kind,
          title: s.title,
          items: [
            for (final i in s.items)
              if (i.track case final x?)
                (
                  kind: i.kind,
                  id: i.id,
                  title: i.title,
                  romanizedTitle: i.romanizedTitle,
                  subtitle: i.subtitle,
                  artwork: i.artwork,
                  track: swap(x),
                )
              else
                i,
          ],
          loading: s.loading,
          error: s.error,
        ),
    ]);
    final s = search.current;
    _search.emit((
      query: s.query,
      kind: s.kind,
      groups: [
        for (final g in s.groups)
          (
            recordingId: g.recordingId,
            primary: swap(g.primary),
            versions: [
              for (final v in g.versions) (kind: v.kind, track: swap(v.track)),
            ],
          ),
      ],
      items: s.items,
      sources: s.sources,
      loading: s.loading,
      hasMore: s.hasMore,
    ));
  }

  Reply _like(TrackView t, bool on) {
    final TrackView changed = (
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
      offlineState: t.offlineState,
      liked: on,
      inListenLater: t.inListenLater,
    );
    _catalog[_catalog.indexOf(t)] = changed;
    _showChanged(changed);
    final v = library.current;
    _library.emit((
      playlists: v.playlists,
      folders: v.folders,
      likedSongs: [
        ...v.likedSongs.where((a) => a.trackId != t.trackId),
        if (on) changed,
      ],
      localFiles: v.localFiles,
      serverLibraries: v.serverLibraries,
      listenLater: v.listenLater,
      tags: v.tags,
    ));
    final q = queue.current;
    final rows = <Entry>[
      for (final e in q.entries)
        e.track.trackId != t.trackId
            ? e
            : (
                track: changed,
                origin: e.origin,
                pinned: e.pinned,
                entryId: e.entryId,
                recommendationReason: e.recommendationReason,
              ),
    ];
    _edit(rows);
    if (playback.current.track?.trackId == t.trackId && q.currentIndex >= 0)
      _state(playback.current.status, entry: rows[q.currentIndex]);
    return Ack(createdId: 'feedback-${_serial++}');
  }

  void insert(Playlist p) {
    final v = library.current;
    _library.emit((
      playlists: [...v.playlists, p],
      folders: v.folders,
      likedSongs: v.likedSongs,
      localFiles: v.localFiles,
      serverLibraries: v.serverLibraries,
      listenLater: v.listenLater,
      tags: v.tags,
    ));
    _playlist[p.playlistId]?.emit(p);
  }

  Set<String> _verified = {};
  Downloads _tiles() {
    final lists = library.current.playlists.where(
      (p) => _pinned.contains(p.playlistId),
    );
    final pins = <String, Set<String>>{};
    for (final p in lists) {
      for (final e in p.entries) {
        (pins[e.track.trackId] ??= <String>{}).add(p.playlistId);
      }
    }
    DownloadItem item(TrackView t) {
      final missing = _missing.contains(t.trackId);
      return (
        track: t,
        state: missing ? OfflineState.failed : OfflineState.ready,
        reason: missing ? t.reason ?? 'Waiting for Wi-Fi' : null,
        pinReasons: (
          manual: _manual.contains(t.trackId),
          automatic: false,
          playlistIds: pins[t.trackId]?.toList() ?? const <String>[],
        ),
      );
    }

    Tile tile(String id, String name, List<DownloadItem> items) => (
      playlistId: id,
      title: name,
      items: items,
      total: items.length,
      ready: items.where((e) => e.state == OfflineState.ready).length,
    );
    final local = _catalog
        .map(item)
        .where(
          (i) =>
              i.state == OfflineState.ready &&
              (i.pinReasons.manual || i.pinReasons.playlistIds.isNotEmpty),
        )
        .toList();
    _verified = local.map((x) => x.track.trackId).toSet();
    return (
      storageUsed: local.length * 4800000,
      storageLimit: downloadSettings.current.storageLimit,
      tiles: [
        tile(offlineLibraryId, 'Offline Library', local),
        for (final p in lists)
          tile(
            p.playlistId,
            p.title,
            p.entries.map((e) => item(e.track)).toList(),
          ),
      ],
    );
  }

  List<Extra> _extras(String id) => [
    for (final k in ExtraKind.values)
      (
        kind: k,
        state: downloadSettings.current.extras[k] != true
            ? ExtraState.off
            : k == ExtraKind.lyrics
            ? ExtraState.missing
            : ExtraState.ready,
        reason:
            k == ExtraKind.lyrics && downloadSettings.current.extras[k] == true
            ? 'No synced lyrics'
            : null,
        storageUsed:
            k == ExtraKind.lyrics || downloadSettings.current.extras[k] != true
            ? 0
            : 42000,
      ),
  ];
  final _extra = <String, _Value<List<Extra>>>{};
  @override
  Read<List<Extra>> offlineExtras(String trackId) =>
      _extra.putIfAbsent(trackId, () => _value(_extras(trackId)));
  @override
  Read<Eq> get eq => _eq;
  @override
  Read<Tuning> get tuning => _tuning;
  @override
  Read<TuningChoices> get tuningChoices => _tuningChoices;
  void publishHearing(HearingCheck value) => _hearing.emit(value);
  Reply? headphoneSearchError;
  int headphoneSearches = 0;
  Completer<Reply>? suggestionGate;
  final suggestionRequests = <({String? device, HeadphoneForm form})>[];
  bool _suggesting = false;
  late final _tuning = _value<Tuning>((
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
  Read<HearingCheck> get hearing => _hearing;
  @override
  Read<bool> get testInterrupted => _testInterrupted;
  final _testInterrupted = _Value<bool>(false);

  /// For tests: a call or an alarm stops the listening test or the hearing check.
  void interruptTest() {
    if (tuning.current.test == null && hearing.current.step == null) return;
    _state(Status.paused);
    _testInterrupted.emit(true);
  }

  @override
  Read<Loudness> get loudness => _loudness;
  static const _hearingSteps = 8;

  /// How many beeps each step of the hearing check takes. The real one takes about six.
  int hearingBeeps = 1;

  /// Whether the check starts with setting the phone's volume. The real one always does.
  bool hearingVolumeStep = false;

  /// For tests: the phone's volume changed during the check.
  void changeHearingVolume() =>
      _Commands(this)._hearingStep(0, volume: true, changed: true);
  static const HearingCheck _noHearing = (
    saved: false,
    enabled: false,
    step: null,
    steps: _hearingSteps,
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
  );
  late final _hearing = _value<HearingCheck>(_noHearing);
  late final _loudness = _value<Loudness>((
    on: true,
    limitDb: 85,
    levelDb: 72,
    weekShare: 0.3,
    warning: null,
  ));

  /// For demos and tests: a warning as the engine would raise it.
  void warnLoudness(LoudnessWarning warning) {
    final l = loudness.current;
    _loudness.emit((
      on: l.on,
      limitDb: l.limitDb,
      levelDb: 92,
      weekShare: l.weekShare,
      warning: warning,
    ));
  }

  late final _tuningChoices = _value<TuningChoices>((
    query: '',
    results: const [],
    guesses: const [
      (
        name: 'Studio One',
        form: HeadphoneForm.overEar,
        source: 'Sample measurements',
      ),
    ],
    suggestions: const [],
    loading: false,
  ));
  static const _headphones = <Headphone>[
    (
      name: 'Studio One',
      form: HeadphoneForm.overEar,
      source: 'Sample measurements',
    ),
    (
      name: 'Pocket Buds (ANC on)',
      form: HeadphoneForm.inEar,
      source: 'Sample measurements',
    ),
    (
      name: 'Pocket Buds (ANC off)',
      form: HeadphoneForm.inEar,
      source: 'Sample measurements',
    ),
  ];

  /// Saved per mode, like the engine does. The fake has one output.
  final _savedTunings = <TuningMode, SavedTuning>{};
  Reply _setTuning({
    TuningMode? mode,
    bool? enabled,
    bool comparing = false,
    TuningTest? test,
    bool? lastTestApplied,
    bool? speaker,
  }) {
    final t = tuning.current;
    final m = mode ?? t.mode;
    _tuning.emit((
      mode: m,
      enabled: enabled ?? t.enabled,
      comparing: comparing,
      current: _savedTunings[m],
      savedModes: List.unmodifiable(_savedTunings.keys),
      test: test,
      lastTestApplied: lastTestApplied,
      hasTaste:
          t.hasTaste || (lastTestApplied == true && t.current?.device != null),
      speaker: speaker ?? t.speaker,
    ));
    return ack;
  }

  final _profiles = <String, List<double>>{
    'Flat': List.filled(10, 0),
    'Bass boost': [5, 6, 5, 2, 0, -1, 0, 0, 1, 1],
    'Vocals': [-3, -2, -2, -1, 1, 3, 4, 2, 0, -1],
    'Acoustic': [1, 2, 1, -1, 0, 2, 2, 1, 3, 1],
    'Warm': [2, 3, 3, 2, 1, 0, -1, -2, -3, -4],
    'Workout': [4, 5, 3, 0, -2, 0, 2, 3, 3, 2],
    'Late night': [-4, -3, 0, 1, 2, 2, 1, 0, -2, -4],
  };
  Reply _tune({
    bool? enabled,
    String? name,
    List<double>? bands,
    double? preamp,
    bool? headroom,
    bool? bypass,
    String? output,
  }) {
    final e = eq.current;
    _eq.emit(
      _eqWith(
        enabled: enabled ?? e.enabled,
        name: name ?? e.activeProfile,
        bands: bands ?? e.bandGains,
        preamp: preamp ?? e.preampDb,
        headroom: headroom ?? e.autoHeadroom,
        bypass: bypass ?? e.bypass,
        output: output ?? e.perOutputProfile,
      ),
    );
    return ack;
  }

  /// The headroom and curve are close to the engine's, not the same.
  Eq _eqWith({
    bool enabled = false,
    String name = 'Flat',
    required List<double> bands,
    double preamp = 0,
    bool headroom = true,
    bool bypass = false,
    String output = '',
  }) {
    final needed = bands.fold<double>(0, max);
    final applied = headroom ? min(preamp, -needed) : preamp;
    final saved = _profiles['Custom'];
    return (
      enabled: enabled,
      presetNames: _profiles.keys.toList(),
      activeProfile: name,
      bandGains: List.unmodifiable(bands),
      preampDb: preamp,
      autoHeadroom: headroom,
      bypass: bypass,
      perOutputProfile: output,
      appliedPreampDb: applied,
      mayDistort: enabled && -applied < needed,
      unsaved:
          name == 'Custom' &&
          (saved == null ||
              [for (var i = 0; i < 10; i++) i]
                  .any((i) => saved[i] != bands[i])),
      response: [
        for (var i = 0; i <= 60; i++)
          (
            hz: 20 * pow(1000, i / 60).toDouble(),
            db: [
              for (final (b, g) in bands.indexed)
                g * exp(-pow(i / 60 * 9.97 - b - 0.63, 2)),
            ].fold<double>(0, (a, b) => a + b),
          ),
      ],
    );
  }

  late final _eq = _value<Eq>(_eqWith(bands: List<double>.filled(10, 0)));
  final _words = <String, _Value<Lyrics>>{};
  _Value<Lyrics> _lines(String trackId) => _words.putIfAbsent(
    trackId,
    () => _value<Lyrics>((
      plain: null,
      lines: trackId == samples.first.trackId
          ? [
              (
                startMs: 0,
                text: 'Rain draws a map across the glass',
                secondLine: null,
              ),
              (
                startMs: 18000,
                text: 'Streetlights drift along the bay',
                secondLine: null,
              ),
              (
                startMs: 42000,
                text: 'We walk the quiet road together',
                secondLine: null,
              ),
              (
                startMs: 58000,
                text: 'The morning finds another way',
                secondLine: null,
              ),
            ]
          : [],
      sourceLabel: trackId == samples.first.trackId ? 'Xendale preview' : '',
      offsetMs: 0,
    )),
  );
  @override
  Read<Lyrics> lyrics(String trackId) => _lines(trackId);
  @override
  late final Commands commands = _Commands(this);
  Timer? _delay, _lookup, _finish;
  bool _stale = false;
  void rejectNextEdit() {
    _stale = true;
  }

  void dispose() {
    for (final f in _desks.values) {
      f.dispose();
    }
    _delay?.cancel();
    _lookup?.cancel();
    _finish?.cancel();
    for (final close in _closers) {
      close();
    }
  }

  void setOffline(bool offline) {
    _net.emit((
      state: offline ? Connection.offline : Connection.online,
      lastChange: DateTime.now().millisecondsSinceEpoch,
    ));
    setProviderOutage(offline ? SourceDownReason.offline : null);
  }

  void setProviderOutage(SourceDownReason? reason, {int? retryAfter}) {
    _sources.emit([
      (
        source: 'Xendale Radio',
        reason: reason,
        retryAfter: reason == null ? null : retryAfter,
        savedPlayable: true,
        localPlayable: true,
        navidromePlayable: true,
        browsingUp: reason == null,
        audioUp: reason == null,
        message: switch (reason) {
          null => 'Available',
          SourceDownReason.offline => 'Offline',
          SourceDownReason.rate_limited => 'Too many requests',
          SourceDownReason.blocked_by_provider =>
            'YouTube is blocking this network for now.',
          SourceDownReason.extractor_outdated => 'Update required',
          SourceDownReason.server_unreachable => 'Server unreachable',
        },
      ),
    ]);
    _home.emit(_homeRows());
    _find(search.current.query, search.current.kind);
  }

  bool _available(TrackView t) {
    if (sources.current.first.audioUp) return true;
    // Materialize the initial snapshot before consulting its verified-ID index.
    if (downloads.current.tiles.isEmpty)
      return t.sourceLabel == 'Local' || t.sourceLabel == 'Navidrome';
    return t.sourceLabel == 'Local' ||
        t.sourceLabel == 'Navidrome' ||
        _verified.contains(t.trackId);
  }

  Rejected get _outage {
    final src = sources.current.first;
    return Rejected(
      switch (src.reason) {
        SourceDownReason.offline => ErrorCode.offline,
        SourceDownReason.rate_limited => ErrorCode.rate_limited,
        SourceDownReason.blocked_by_provider => ErrorCode.blocked_by_provider,
        SourceDownReason.extractor_outdated => ErrorCode.extractor_outdated,
        SourceDownReason.server_unreachable => ErrorCode.server_unreachable,
        null => ErrorCode.source_down,
      },
      src.message,
      src.retryAfter,
    );
  }

  List<SearchGroup> _groups(String q) {
    final groups = <String, List<TrackView>>{};
    for (final t in samples) {
      if (!_available(t)) continue;
      groups.putIfAbsent(t.title, () => []).add(t);
    }
    return groups.values
        .where(
          (g) => g.any(
            (t) => [
              t.title,
              t.romanizedTitle ?? '',
              ...t.artists.map((a) => a.name),
              t.album.title,
              t.versionLabel,
            ].join(' ').toLowerCase().contains(q.toLowerCase().trim()),
          ),
        )
        .map<SearchGroup>(
          (g) => (
            recordingId: 'rec-${g.first.trackId}',
            primary: g.first,
            versions: [
              for (final t in g)
                (
                  kind: t == g.first ? VersionKind.original : VersionKind.live,
                  track: t,
                ),
            ],
          ),
        )
        .toList();
  }

  List<MediaItem> _other(String q, SearchKind k) {
    final items = <(MediaKind, String), MediaItem>{};
    void add(MediaKind kind, String id, String title) {
      if (title.toLowerCase().contains(q.trim().toLowerCase()))
        items[(kind, id)] = (
          kind: kind,
          id: id,
          title: title,
          romanizedTitle: null,
          subtitle: kind.name,
          artwork: null,
          track: null,
        );
    }

    for (final t in samples) {
      if (k == SearchKind.all || k == SearchKind.artists)
        for (final a in t.artists) {
          add(MediaKind.artist, a.artistId, a.name);
        }
      if (k == SearchKind.all || k == SearchKind.albums)
        add(MediaKind.album, t.album.albumId!, t.album.title);
    }
    if (k == SearchKind.all || k == SearchKind.playlists)
      for (final p in library.current.playlists) {
        add(MediaKind.playlist, p.playlistId, p.title);
      }
    return items.values.toList();
  }

  int _pages = 1;
  SearchView _page(String q, SearchKind kind, {bool loading = false}) {
    final groups =
        !loading && (kind == SearchKind.all || kind == SearchKind.songs)
        ? _groups(q)
        : <SearchGroup>[];
    final items = loading ? <MediaItem>[] : _other(q, kind);
    final limit =
        _pages *
        switch (kind) {
          SearchKind.all => 6,
          SearchKind.playlists => 1,
          _ => 4,
        };
    return (
      query: q,
      kind: kind,
      groups: groups.take(limit).toList(),
      items: items.take(limit).toList(),
      sources: sources.current,
      loading: loading,
      hasMore: groups.length > limit || items.length > limit,
    );
  }

  void _find(String q, SearchKind kind) {
    _lookup?.cancel();
    _pages = 1;
    _search.emit(_page(q, kind, loading: true));
    _lookup = Timer(const Duration(milliseconds: 240), () {
      _search.emit(_page(q, kind));
      if (q.trim().isNotEmpty)
        _recentSearches.emit(
          {q.trim(), ..._recentSearches.current}.take(10).toList(),
        );
    });
  }

  void _edit(
    List<Entry> rows, {
    int? index,
    Repeat? repeat,
    Shuffle? shuffle,
    String? playlistId,
    EndBehaviour? end,
    QueuePoint? Function()? point,
    List<LinkedPlaylist>? linked,
    List<QueueGroup>? groups,
  }) {
    final q = queue.current;
    final at = point == null ? q.point : point();
    final whole = _whole(groups ?? q.groups, rows);
    _queue.emit((
      revision: q.revision + 1,
      entries: List.unmodifiable(rows),
      currentIndex:
          index ??
          rows.indexWhere((e) => e.entryId == playback.current.entryId),
      repeat: repeat ?? q.repeat,
      shuffle: shuffle ?? q.shuffle,
      playlistId: end == null ? q.playlistId : playlistId,
      temporary: false,
      endBehaviour: end ?? q.endBehaviour,
      point: _pointIn(at, q.groups, whole, rows),
      linkedPlaylists: List.unmodifiable(linked ?? q.linkedPlaylists),
      groups: whole,
    ));
  }

  static bool _ofGroup(QueuePointKind? k) =>
      k == QueuePointKind.stopAfterGroup || k == QueuePointKind.loopGroup;

  /// A point on a group follows that; any other its song.
  static QueuePoint? _pointIn(
    QueuePoint? p,
    List<QueueGroup> before,
    List<QueueGroup> groups,
    List<Entry> rows,
  ) {
    if (p == null) return null;
    if (!_ofGroup(p.kind)) {
      return rows.any((e) => e.entryId == p.entryId) ? p : null;
    }
    final id = [
      ...groups,
      ...before,
    ].where((g) => g.entryIds.contains(p.entryId)).firstOrNull?.groupId;
    final g = groups.where((g) => g.groupId == id).firstOrNull;
    return g == null ? null : (entryId: g.entryIds.last, kind: p.kind);
  }

  /// A group is all that lies from its first to its last song, and at least two.
  static List<QueueGroup> _whole(List<QueueGroup> groups, List<Entry> rows) => [
    for (final g in groups)
      if ([
            for (final (i, e) in rows.indexed)
              if (g.entryIds.contains(e.entryId)) i,
          ]
          case [final first, ..., final last])
        (
          groupId: g.groupId,
          name: g.name,
          entryIds: [for (final e in rows.sublist(first, last + 1)) e.entryId],
        ),
  ];

  /// The songs each grouped one was between: the one before it, and the next one
  /// outside its group.
  final _homes = <String, List<({String id, String? after, String? before})>>{};
  ({QueueView queue, List<Entry> removed})? _undoable;

  String? _groupOf(String entryId) => queue.current.groups
      .where((g) => g.entryIds.contains(entryId))
      .firstOrNull
      ?.groupId;

  /// The groups without some of their songs.
  List<QueueGroup> _groupsWithout(Iterable<String> ids) => [
    for (final g in queue.current.groups)
      (
        groupId: g.groupId,
        name: g.name,
        entryIds: [
          for (final e in g.entryIds)
            if (!ids.contains(e)) e,
        ],
      ),
  ].where((g) => g.entryIds.length > 1).toList();

  /// Drops upcoming suggestions of a song that must not be suggested.
  void _unsuggest(String trackId) {
    final q = queue.current;
    _edit([
      for (final (i, e) in q.entries.indexed)
        if (i <= q.currentIndex ||
            e.track.trackId != trackId ||
            e.origin != Origin.radio ||
            e.pinned)
          e,
    ]);
  }

  void _setPlaylists(List<Playlist> all) {
    final v = library.current;
    _library.emit((
      playlists: List.unmodifiable(all),
      folders: v.folders,
      likedSongs: v.likedSongs,
      localFiles: v.localFiles,
      serverLibraries: v.serverLibraries,
      listenLater: v.listenLater,
      tags: v.tags,
    ));
    _downloads.emit(_tiles());
  }

  /// One edit of a playlist the listener made; [change] returns null when it can't be.
  Reply _editPlaylist(
    String id,
    int revision,
    Playlist? Function(Playlist p) change,
  ) {
    final all = library.current.playlists;
    final i = all.indexWhere((p) => p.playlistId == id);
    if (i < 0) return const Rejected(ErrorCode.not_found);
    if (!all[i].editable) return invalid;
    if (all[i].revision != revision) {
      return const Rejected(ErrorCode.stale_revision);
    }
    final p = change(all[i]);
    if (p == null) return invalid;
    _setPlaylists([...all]..[i] = p);
    _playlist[id]?.emit(p);
    return ack;
  }

  /// Another fake for each edited playlist: its queue is the playlist, so the edits work
  /// the same in both.
  final _desks = <String, FakeAppApi>{};

  Future<Reply> _arrange(
    String id,
    int revision,
    Future<Reply> Function(Commands c, int revision) edit,
  ) async {
    if (id == offlineLibraryId) return invalid;
    final p = library.current.playlists
        .where((p) => p.playlistId == id)
        .firstOrNull;
    if (p == null) return const Rejected(ErrorCode.not_found);
    if (!p.editable) return invalid;
    if (p.revision != revision) return const Rejected(ErrorCode.stale_revision);
    // Undo is for the last edited playlist only.
    _desks.removeWhere((k, f) {
      if (k != id) f.dispose();
      return k != id;
    });
    final desk = _desks[id] ??= FakeAppApi().._serial = _serial;
    final q = desk.queue.current;
    desk._queue.emit((
      revision: q.revision + 1,
      entries: [
        for (final e in p.entries)
          (
            entryId: e.entryId,
            track: e.track,
            origin: Origin.manual,
            pinned: false,
            recommendationReason: null,
          ),
      ],
      currentIndex: -1,
      repeat: q.repeat,
      shuffle: q.shuffle,
      endBehaviour: q.endBehaviour,
      playlistId: null,
      temporary: false,
      point: null,
      linkedPlaylists: const [],
      groups: p.groups,
    ));
    final reply = await edit(desk.commands, desk.queue.current.revision);
    if (reply is Rejected) return reply;
    final now = desk.queue.current;
    final done = _editPlaylist(
      id,
      revision,
      (p) => _changed(
        p,
        entries: [
          for (final e in now.entries) (entryId: e.entryId, track: e.track),
        ],
        groups: now.groups,
      ),
    );
    return done is Rejected ? done : reply;
  }

  /// The groups of a playlist whose songs are in the queue as `rows`.
  List<QueueGroup> _groupsLike(String kind, String id, List<Entry> rows) {
    final p = kind == 'playlist' ? playlist(id).current : null;
    if (p == null || p.entries.length != rows.length) return const [];
    return [
      for (final g in p.groups)
        (
          groupId: 'group-${_serial++}',
          name: g.name,
          entryIds: [
            for (final (i, e) in p.entries.indexed)
              if (g.entryIds.contains(e.entryId)) rows[i].entryId,
          ],
        ),
    ];
  }

  static Playlist _changed(
    Playlist p, {
    String? title,
    String? description,
    List<({String entryId, TrackView track})>? entries,
    List<QueueGroup>? groups,
  }) {
    final rows = entries ?? p.entries;
    return (
      playlistId: p.playlistId,
      revision: p.revision + 1,
      title: title ?? p.title,
      description: description ?? p.description,
      artwork: rows.firstOrNull?.track.artwork,
      owner: p.owner,
      entries: List.unmodifiable(rows),
      totalDuration: rows.fold<int>(0, (n, e) => n + e.track.durationMs),
      offlineState: p.offlineState,
      smart: p.smart,
      folderId: p.folderId,
      groups: List.unmodifiable(groups ?? p.groups),
      editable: p.editable,
    );
  }

  List<TrackView>? _collection(String kind, String id) => switch (kind) {
    'album' => album(id).current?.tracks,
    'playlist' => playlist(id).current?.entries.map((e) => e.track).toList(),
    _ => null,
  };

  Reply _check(int revision, Reply Function(List<Entry>) fn) {
    final q = queue.current;
    if (_stale) {
      _stale = false;
      _edit([...q.entries, _make(samples.last)]);
    }
    if (revision != queue.current.revision)
      return const Rejected(ErrorCode.stale_revision);
    return fn([...q.entries]);
  }

  int _at() {
    final p = playback.current;
    return (p.positionMs +
            (p.status == Status.playing
                ? DateTime.now().millisecondsSinceEpoch - p.sampledAt
                : 0))
        .clamp(0, p.durationMs);
  }

  void failPlayback(ErrorCode code) => _state(Status.error, errorCode: code);

  void _state(
    Status status, {
    ErrorCode? errorCode,
    Entry? entry,
    int? ms,
    int? volume,
    String? route,
  }) {
    _delay?.cancel();
    _finish?.cancel();
    final p = playback.current, t = entry?.track ?? p.track;
    _playback.emit((
      status: status,
      entryId: entry?.entryId ?? p.entryId,
      track: t,
      positionMs: ms ?? _at(),
      sampledAt: DateTime.now().millisecondsSinceEpoch,
      durationMs: t?.durationMs ?? 0,
      volume: volume ?? p.volume,
      outputRouteName: route ?? p.outputRouteName,
      errorCode: errorCode,
    ));
    if (status == Status.playing)
      _finish = Timer(
        Duration(
          milliseconds:
              playback.current.durationMs - playback.current.positionMs,
        ),
        () => _state(Status.ended),
      );
  }

  Reply _play(int i) {
    final rows = queue.current.entries;
    if (i < 0 || i >= rows.length) return const Rejected(ErrorCode.not_found);
    final e = rows[i];
    if (e.track.availability == Availability.unavailable)
      return Rejected(ErrorCode.unavailable, e.track.reason ?? 'Unavailable');
    if (!_available(e.track)) return _outage;
    _edit(rows, index: i);
    _state(Status.loading, entry: e, ms: 0);
    _delay = Timer(const Duration(milliseconds: 180), () {
      _state(Status.buffering);
      _delay = Timer(
        const Duration(milliseconds: 280),
        () => _state(Status.playing),
      );
    });
    return ack;
  }
}

class _Commands implements Commands {
  _Commands(this.f);
  final FakeAppApi f;
  QueueView get q => f.queue.current;
  TrackView? track(String id) =>
      f._catalog.where((t) => t.trackId == id).firstOrNull;
  @override
  Future<Reply> play({
    required String commandId,
    String? trackId,
    String? entryId,
  }) async {
    if ((trackId == null) == (entryId == null)) return invalid;
    if (trackId != null) {
      final t = track(trackId);
      if (t == null) return const Rejected(ErrorCode.not_found);
      if (t.availability == Availability.unavailable)
        return Rejected(ErrorCode.unavailable, t.reason ?? 'Unavailable');
      if (!f._available(t)) return f._outage;
      if (f._following) return f._playPick(t);
      final i = q.entries.indexWhere((e) => e.track.trackId == trackId);
      if (i >= 0) return f._play(i);
      f._edit([...q.entries, f._make(t)]);
      return f._play(q.entries.length - 1);
    }
    final i = q.entries.indexWhere((e) => e.entryId == entryId);
    if (i >= 0 && f._following) return f._playPick(q.entries[i].track);
    return f._play(i);
  }

  @override
  Future<Reply> playCollection({
    required String commandId,
    required String kind,
    required String id,
    required int startIndex,
    required bool shuffle,
  }) async {
    final tracks = switch (kind) {
      'album' => f.album(id).current?.tracks,
      'homeShelf' => [
        for (final s in f.home.current)
          if (s.shelfId == id)
            for (final i in s.items) ?i.track,
      ],
      'playlist' =>
        f.playlist(id).current?.entries.map((e) => e.track).toList(),
      _ => null,
    };
    if (tracks == null || startIndex < 0 || startIndex >= tracks.length)
      return invalid;
    final rows = [for (final t in tracks) f._make(t)];
    if (shuffle) {
      rows.shuffle();
      // Not with the sample that cannot play: that made tests fail now and then.
      final i = rows.indexWhere(
        (e) => e.track.availability != Availability.unavailable,
      );
      if (i >= 0) rows.insert(startIndex, rows.removeAt(i));
    }
    final first = rows[startIndex].track;
    if (f._following) return f._playPick(first);
    if (!f._available(first)) return f._outage;
    if (first.availability == Availability.unavailable)
      return Rejected(ErrorCode.unavailable, first.reason ?? 'Unavailable');
    f._edit(
      rows,
      groups: shuffle ? const [] : f._groupsLike(kind, id, rows),
      index: startIndex,
      shuffle: shuffle ? Shuffle.tracks : Shuffle.off,
    );
    return f._play(startIndex);
  }

  @override
  Future<Reply> pause({required String commandId}) async {
    f._state(Status.paused);
    return ack;
  }

  @override
  Future<Reply> resume({required String commandId}) async {
    f._testInterrupted.emit(false);
    f._state(
      Status.playing,
      ms: f.playback.current.status == Status.ended ? 0 : null,
    );
    return ack;
  }

  @override
  Future<Reply> seek({required String commandId, required int ms}) async {
    if (ms < 0 || ms > f.playback.current.durationMs) return invalid;
    if (f.deferSeek) {
      f.pendingSeek = ms;
      return f.seekGate?.future ?? Future.value(ack);
    }
    f._state(
      f.playback.current.status == Status.playing
          ? Status.playing
          : Status.paused,
      ms: ms,
    );
    return ack;
  }

  @override
  Future<Reply> seekBy({required String commandId, required int ms}) async {
    return seek(
      commandId: commandId,
      ms: (f._at() + ms).clamp(0, f.playback.current.durationMs),
    );
  }

  @override
  Future<Reply> next({required String commandId}) async {
    final here = q.point?.entryId == f.playback.current.entryId;
    if (here && q.point?.kind == QueuePointKind.loopTo) return f._play(0);
    if (here && q.point?.kind == QueuePointKind.loopGroup) {
      final g = q.groups.firstWhere(
        (g) => g.entryIds.contains(q.point!.entryId),
      );
      return f._play(
        q.entries.indexWhere((e) => e.entryId == g.entryIds.first),
      );
    }
    if (here) f._edit([...q.entries], point: () => null);
    return f._play(q.currentIndex + 1);
  }

  @override
  Future<Reply> previous({required String commandId}) async {
    return f._play(q.currentIndex - 1);
  }

  @override
  Future<Reply> setVolume({
    required String commandId,
    required int volume,
  }) async {
    if (volume < 0 || volume > 100) return invalid;
    f._state(f.playback.current.status, volume: volume);
    return ack;
  }

  @override
  Future<Reply> selectOutput({
    required String commandId,
    required String outputId,
  }) async {
    final a = f.outputs.current.available;
    final out = a.where((o) => o.id == outputId).firstOrNull;
    if (out == null) return invalid;
    f._outputs.emit((available: a, selected: out.id));
    f._state(f.playback.current.status, route: out.name);
    return ack;
  }

  @override
  Future<Reply> playTemporarily({
    required String commandId,
    required List<String> trackIds,
  }) async {
    return unsupported;
  }

  void _publishAdded(List<Entry> rows, [List<QueueGroup> groups = const []]) {
    final first = q.entries.isEmpty && rows.isNotEmpty;
    f._edit(rows, index: first ? 0 : null, groups: [...q.groups, ...groups]);
    if (first) f._state(Status.paused, entry: rows.first, ms: 0);
  }

  @override
  Future<Reply> playNext({
    required String commandId,
    required int expectedRevision,
    required String trackId,
  }) async {
    return f._check(expectedRevision, (rows) {
      final t = track(trackId);
      if (t == null) return invalid;
      f._pick(t);
      rows.insert(q.currentIndex + 1, f._make(t));
      _publishAdded(rows);
      return ack;
    });
  }

  @override
  Future<Reply> addToQueue({
    required String commandId,
    required int expectedRevision,
    required List<String> trackIds,
  }) async {
    return f._check(expectedRevision, (rows) {
      for (final id in trackIds) {
        final t = track(id);
        if (t == null) return invalid;
        rows.add(f._make(t));
      }
      for (final t in rows.skip(q.entries.length)) {
        f._pick(t.track);
      }
      _publishAdded(rows);
      return ack;
    });
  }

  Reply _insert(
    List<Entry> rows,
    String? after,
    List<Entry> added, [
    List<QueueGroup> groups = const [],
  ]) {
    final radio = rows.indexWhere(
      (e) =>
          e.origin == Origin.radio &&
          !e.pinned &&
          f._groupOf(e.entryId) == null,
      q.currentIndex + 1,
    );
    var at = radio < 0 ? rows.length : radio;
    if (after != null) {
      at = rows.indexWhere((e) => e.entryId == after) + 1;
      if (at == 0) return const Rejected(ErrorCode.not_found);
    }
    rows.insertAll(at, added);
    _publishAdded(rows, groups);
    return ack;
  }

  @override
  Future<Reply> insertAfter({
    required String commandId,
    required int expectedRevision,
    required String entryId,
    required List<String> trackIds,
  }) async {
    return f._check(expectedRevision, (rows) {
      final songs = [for (final id in trackIds) ?track(id)];
      if (songs.length != trackIds.length) return invalid;
      return _insert(rows, entryId, [for (final t in songs) f._make(t)]);
    });
  }

  @override
  Future<Reply> addCollectionToQueue({
    required String commandId,
    required String kind,
    required String id,
    String? afterEntryId,
  }) async {
    final songs = f._collection(kind, id);
    if (songs == null || songs.isEmpty) {
      return const Rejected(ErrorCode.not_found);
    }
    final added = [for (final t in songs) f._make(t)];
    return _insert(
      [...q.entries],
      afterEntryId,
      added,
      f._groupsLike(kind, id, added),
    );
  }

  @override
  Future<Reply> setQueuePoint({
    required String commandId,
    required int expectedRevision,
    required QueuePoint? point,
  }) async {
    return f._check(expectedRevision, (rows) {
      final i = rows.indexWhere((e) => e.entryId == point?.entryId);
      if (point != null && i < 0) return const Rejected(ErrorCode.not_found);
      if (point != null && i < q.currentIndex) return invalid;
      if (FakeAppApi._ofGroup(point?.kind) &&
          f._groupOf(point!.entryId) == null) {
        return const Rejected(ErrorCode.not_found);
      }
      f._edit(rows, point: () => point);
      return ack;
    });
  }

  @override
  Future<Reply> linkPlaylist({
    required String commandId,
    required String playlistId,
  }) async {
    final p = f.playlist(playlistId).current;
    if (p == null) return const Rejected(ErrorCode.not_found);
    final linkId = 'link-${f._serial++}';
    f._edit(
      [...q.entries],
      linked: [
        ...q.linkedPlaylists,
        (
          linkId: linkId,
          playlistId: p.playlistId,
          title: p.title,
          artwork: p.artwork,
          trackCount: p.entries.length,
        ),
      ],
    );
    return Ack(createdId: linkId);
  }

  @override
  Future<Reply> unlinkPlaylist({
    required String commandId,
    required int expectedRevision,
    required String linkId,
  }) async {
    return f._check(expectedRevision, (rows) {
      final all = [...q.linkedPlaylists];
      final i = all.indexWhere((l) => l.linkId == linkId);
      if (i < 0) return const Rejected(ErrorCode.not_found);
      f._edit(rows, linked: all..removeAt(i));
      return ack;
    });
  }

  @override
  Future<Reply> moveLinkedPlaylist({
    required String commandId,
    required int expectedRevision,
    required String linkId,
    required int toIndex,
  }) async {
    return f._check(expectedRevision, (rows) {
      final all = [...q.linkedPlaylists];
      final i = all.indexWhere((l) => l.linkId == linkId);
      if (i < 0) return const Rejected(ErrorCode.not_found);
      if (toIndex < 0 || toIndex >= all.length) return invalid;
      final l = all.removeAt(i);
      f._edit(rows, linked: all..insert(toIndex, l));
      return ack;
    });
  }

  @override
  Future<Reply> remove({
    required String commandId,
    required int expectedRevision,
    required String entryId,
  }) async {
    return removeEntries(
      commandId: commandId,
      expectedRevision: expectedRevision,
      entryIds: [entryId],
    );
  }

  @override
  Future<Reply> move({
    required String commandId,
    required int expectedRevision,
    required String entryId,
    required int toIndex,
  }) async {
    return moveEntries(
      commandId: commandId,
      expectedRevision: expectedRevision,
      entryIds: [entryId],
      toIndex: toIndex,
    );
  }

  /// An edit of several entries that can be undone.
  Reply _several(
    int revision,
    List<String> ids,
    Reply Function(List<Entry> rows, List<Entry> chosen) edit,
  ) => f._check(revision, (rows) {
    if (ids.isEmpty || ids.toSet().length != ids.length) return invalid;
    final chosen = [
      for (final id in ids) ...rows.where((e) => e.entryId == id),
    ];
    if (chosen.length != ids.length) {
      return const Rejected(ErrorCode.not_found);
    }
    f._undoable = (queue: q, removed: const []);
    return edit(rows, chosen);
  });

  @override
  Future<Reply> moveEntries({
    required String commandId,
    required int expectedRevision,
    required List<String> entryIds,
    required int toIndex,
  }) async => _several(expectedRevision, entryIds, (rows, chosen) {
    rows.removeWhere(chosen.contains);
    final to = toIndex.clamp(0, rows.length);
    final above = to == 0 ? null : f._groupOf(rows[to - 1].entryId);
    final below = to == rows.length ? null : f._groupOf(rows[to].entryId);
    rows.insertAll(to, chosen);
    final leaving = {...entryIds};
    if (above == null || above != below) {
      for (final g in q.groups) {
        final own = g.entryIds.where(entryIds.contains).toSet();
        if (own.isEmpty) continue;
        final run = entryIds.skipWhile((e) => !own.contains(e));
        final keep = own.length == g.entryIds.length
            ? run.takeWhile(own.contains)
            : above == g.groupId
            ? entryIds.takeWhile(own.contains)
            : below == g.groupId
            ? entryIds.reversed.takeWhile(own.contains)
            : const <String>[];
        if (own.length < g.entryIds.length || keep.length == own.length) {
          leaving.removeAll(keep.toList());
        }
      }
    }
    f._edit(rows, groups: f._groupsWithout(leaving));
    return ack;
  });

  @override
  Future<Reply> removeEntries({
    required String commandId,
    required int expectedRevision,
    required List<String> entryIds,
  }) async => _several(expectedRevision, entryIds, (rows, chosen) {
    f._undoable = (queue: q, removed: chosen);
    final active = q.currentIndex >= 0 && chosen.contains(rows[q.currentIndex]);
    final next = rows
        .skip(q.currentIndex < 0 ? 0 : q.currentIndex)
        .where((e) => !chosen.contains(e))
        .firstOrNull;
    rows.removeWhere(chosen.contains);
    f._edit(rows);
    if (!active) return ack;
    if (next != null) return f._play(rows.indexOf(next));
    f._state(Status.ended);
    final p = f.playback.current;
    f._playback.emit((
      entryId: null,
      track: null,
      status: Status.ended,
      positionMs: 0,
      durationMs: 0,
      sampledAt: p.sampledAt,
      volume: p.volume,
      outputRouteName: p.outputRouteName,
      errorCode: null,
    ));
    return ack;
  });

  @override
  Future<Reply> undoQueueEdit({
    required String commandId,
    required int expectedRevision,
  }) async => f._check(expectedRevision, (rows) {
    final u = f._undoable;
    if (u == null) return const Rejected(ErrorCode.not_found);
    f._undoable = null;
    final old = [
      for (final e in u.queue.entries)
        if (rows.contains(e) || u.removed.contains(e)) e,
    ];
    // What was added since stays, after the entry it follows now.
    for (final (i, e) in rows.indexed) {
      if (old.contains(e)) continue;
      old.insert(i == 0 ? 0 : old.indexOf(rows[i - 1]) + 1, e);
    }
    f._edit(old, point: () => u.queue.point, groups: u.queue.groups);
    return ack;
  });

  @override
  Future<Reply> groupEntries({
    required String commandId,
    required int expectedRevision,
    required List<String> entryIds,
    QueuePointKind? point,
  }) async => _several(expectedRevision, entryIds, (rows, chosen) {
    if (chosen.length < 2) return invalid;
    if (point != null && !FakeAppApi._ofGroup(point)) return invalid;
    final now = q.currentIndex < 0 ? null : rows[q.currentIndex];
    if (chosen.remove(now)) chosen.insert(0, now!);
    final first = chosen
        .map(rows.indexOf)
        .firstWhere(
          (i) => i >= q.currentIndex,
          orElse: () => rows.indexOf(chosen.first),
        );
    final id = 'group-${f._serial++}';
    f._homes[id] = [
      for (final (i, e) in rows.indexed)
        if (chosen.contains(e))
          (
            id: e.entryId,
            after: i == 0 ? null : rows[i - 1].entryId,
            before: rows
                .skip(i + 1)
                .where((x) => !chosen.contains(x))
                .firstOrNull
                ?.entryId,
          ),
    ];
    final to = rows.take(first).where((e) => !chosen.contains(e)).length;
    rows.removeWhere(chosen.contains);
    final others = f._groupsWithout(entryIds);
    rows.insertAll(_pastGroup(rows, others, to), chosen);
    f._edit(
      rows,
      point: point == null
          ? null
          : () => (entryId: chosen.last.entryId, kind: point),
      groups: [
        ...others,
        (
          groupId: id,
          name: null,
          entryIds: [for (final e in chosen) e.entryId],
        ),
      ],
    );
    return Ack(createdId: id);
  });

  @override
  Future<Reply> renameGroup({
    required String commandId,
    required int expectedRevision,
    required String groupId,
    required String name,
  }) async => f._check(expectedRevision, (rows) {
    if (name.trim().length > 40) return invalid;
    if (!q.groups.any((g) => g.groupId == groupId)) {
      return const Rejected(ErrorCode.not_found);
    }
    f._edit(
      rows,
      groups: [
        for (final g in q.groups)
          g.groupId != groupId
              ? g
              : (
                  groupId: groupId,
                  name: name.trim().isEmpty ? null : name.trim(),
                  entryIds: g.entryIds,
                ),
      ],
    );
    return ack;
  });

  /// Always the reverse order, so that previews and tests know what to expect.
  @override
  Future<Reply> shuffleEntries({
    required String commandId,
    required int expectedRevision,
    required List<String> entryIds,
  }) async {
    final old = [
      for (final e in q.entries.skip(q.currentIndex + 1))
        if (entryIds.contains(e.entryId)) e.entryId,
    ];
    if (old.length < 2) return invalid;
    final group = f._groupOf(old.first);
    var to = q.entries.indexWhere((e) => e.entryId == old.first);
    if (old.any((e) => f._groupOf(e) != group)) {
      final rest = [
        for (final e in q.entries)
          if (!old.contains(e.entryId)) e,
      ];
      to = _pastGroup(rest, q.groups, to);
    }
    return moveEntries(
      commandId: commandId,
      expectedRevision: expectedRevision,
      entryIds: old.reversed.toList(),
      toIndex: to,
    );
  }

  /// `at`, or the index after the group that it is inside of.
  static int _pastGroup(List<Entry> rows, List<QueueGroup> groups, int at) {
    bool inside(int i) =>
        i > 0 &&
        i < rows.length &&
        groups.any(
          (g) =>
              g.entryIds.contains(rows[i - 1].entryId) &&
              g.entryIds.contains(rows[i].entryId),
        );
    while (inside(at)) at++;
    return at;
  }

  @override
  Future<Reply> ungroup({
    required String commandId,
    required int expectedRevision,
    required String groupId,
    List<String>? entryIds,
  }) async {
    final g = q.groups.where((g) => g.groupId == groupId).firstOrNull;
    if (g == null) return const Rejected(ErrorCode.not_found);
    if (entryIds?.every(g.entryIds.contains) == false) return invalid;
    return _several(expectedRevision, entryIds ?? g.entryIds, (rows, chosen) {
      final out = {for (final e in chosen) e.entryId};
      final now = q.currentIndex < 0 ? null : q.entries[q.currentIndex].entryId;
      if (out.contains(now)) {
        out.addAll(g.entryIds.takeWhile((e) => e != now));
      }
      if (g.entryIds.length < out.length + 2) out.addAll(g.entryIds);
      final groups = f._groupsWithout(out);
      int find(String? id) => rows.indexWhere((e) => e.entryId == id);
      final homes = [
        ...?f._homes[groupId],
        for (final e in g.entryIds)
          if (f._homes[groupId]?.any((h) => h.id == e) != true)
            (id: e, after: null, before: null),
      ];
      for (final h in homes.where((h) => out.contains(h.id))) {
        final i = find(h.id);
        if (i < 0) continue;
        final current = find(now);
        final after = find(h.after), before = find(h.before);
        final int at;
        if (i > current && after >= 0 && after >= current) {
          at = after + 1;
        } else if (i > current && before > current) {
          at = before;
        } else {
          at = i;
        }
        final e = rows.removeAt(i);
        rows.insert(_pastGroup(rows, groups, at > i ? at - 1 : at), e);
      }
      f._edit(rows, groups: groups);
      return ack;
    });
  }

  @override
  Future<Reply> pinEntry({
    required String commandId,
    required String entryId,
    required bool on,
    required int expectedRevision,
  }) async {
    return f._check(expectedRevision, (rows) {
      final i = rows.indexWhere((e) => e.entryId == entryId);
      if (i < 0) return invalid;
      final e = rows[i];
      rows[i] = (
        entryId: e.entryId,
        track: e.track,
        origin: e.origin,
        pinned: on,
        recommendationReason: e.recommendationReason,
      );
      f._edit(rows);
      return ack;
    });
  }

  @override
  Future<Reply> setRepeat({
    required String commandId,
    required int expectedRevision,
    required Repeat repeat,
  }) async {
    return f._check(expectedRevision, (rows) {
      f._edit(rows, repeat: repeat);
      return ack;
    });
  }

  @override
  Future<Reply> setShuffle({
    required String commandId,
    required int expectedRevision,
    required Shuffle mode,
  }) async {
    return f._check(expectedRevision, (rows) {
      f._undoable = null;
      f._edit(rows, shuffle: mode);
      return ack;
    });
  }

  @override
  Future<Reply> setEndBehaviour({
    required String commandId,
    required int expectedRevision,
    required EndBehaviour behaviour,
    String? playlistId,
  }) async {
    return f._check(expectedRevision, (rows) {
      if (behaviour == EndBehaviour.playFallbackPlaylist && playlistId == null)
        return invalid;
      f._edit(rows, end: behaviour, playlistId: playlistId);
      return ack;
    });
  }

  @override
  Future<Reply> clearAutoplay({
    required String commandId,
    required int expectedRevision,
  }) async {
    return f._check(expectedRevision, (rows) {
      rows.removeWhere(
        (e) =>
            e.origin == Origin.radio &&
            !e.pinned &&
            f._groupOf(e.entryId) == null &&
            e.entryId != f.playback.current.entryId,
      );
      f._edit(rows);
      return ack;
    });
  }

  @override
  Future<Reply> clearQueue({
    required String commandId,
    required int expectedRevision,
  }) async {
    return f._check(expectedRevision, (rows) {
      rows.removeWhere((e) => e.entryId != f.playback.current.entryId);
      f._undoable = null;
      f._edit(rows, point: () => null, linked: const []);
      return ack;
    });
  }

  @override
  Future<Reply> linkTracks({
    required String commandId,
    required String trackA,
    required String trackB,
    required int expectedRevision,
  }) async {
    return f._check(expectedRevision, (rows) {
      final a = track(trackA), b = track(trackB);
      if (a == null || b == null) return invalid;
      final rules = f.linkedTracks.current;
      String? cursor = trackB;
      while (cursor != null) {
        if (cursor == trackA) return const Rejected(ErrorCode.cycle_rejected);
        cursor = rules
            .where((r) => r.trackA.trackId == cursor)
            .firstOrNull
            ?.trackB
            .trackId;
      }
      f._linkedTracks.emit([
        ...rules.where((r) => r.trackA.trackId != trackA),
        (ruleId: commandId, trackA: a, trackB: b),
      ]);
      f._edit(rows);
      return Ack(createdId: commandId);
    });
  }

  @override
  Future<Reply> unlinkTracks({
    required String commandId,
    required String ruleId,
    required int expectedRevision,
  }) async {
    return f._check(expectedRevision, (rows) {
      f._linkedTracks.emit(
        f.linkedTracks.current.where((r) => r.ruleId != ruleId).toList(),
      );
      f._edit(rows);
      return ack;
    });
  }

  @override
  Future<Reply> setCrossfade({
    required String commandId,
    required double seconds,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setGapless({
    required String commandId,
    required bool on,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setNormalisation({
    required String commandId,
    required bool on,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> startHoldPreview({
    required String commandId,
    required String trackId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> endHoldPreview({required String commandId}) async {
    return unsupported;
  }

  @override
  Future<Reply> search({
    required String commandId,
    required String query,
    SearchKind kind = SearchKind.all,
  }) async {
    f._find(query, kind);
    return ack;
  }

  @override
  Future<Reply> loadWaveformDetail({
    required String commandId,
    required String trackId,
    required int startMs,
    required int endMs,
    required int points,
  }) async => unsupported;

  @override
  Future<Reply> loadMore({
    required String commandId,
    required LoadTarget target,
  }) async {
    if (target != LoadTarget.search) return unsupported;
    final s = f.search.current;
    if (!s.loading && s.hasMore) {
      f._pages++;
      f._search.emit(f._page(s.query, s.kind));
    }
    return ack;
  }

  @override
  Future<Reply> openLink({
    required String commandId,
    required String text,
  }) async {
    return previewImport(commandId: commandId, link: text);
  }

  @override
  Future<Reply> clearRecentSearches({required String commandId}) async {
    return unsupported;
  }

  @override
  Future<Reply> removeRecentSearch({
    required String commandId,
    required String query,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> loadHome({required String commandId}) async {
    f._home.emit(f._homeRows());
    return ack;
  }

  @override
  Future<Reply> refreshHome({required String commandId}) async {
    f._home.emit(f._homeRows());
    return ack;
  }

  @override
  Future<Reply> setTasteLanguages({
    required String commandId,
    required List<String> codes,
  }) async {
    final all = f.taste.current.languages;
    if (!codes.every((c) => all.any((l) => l.code == c))) return invalid;
    f._setTaste(
      languages: [
        for (final l in all)
          (
            code: l.code,
            name: l.name,
            nativeName: l.nativeName,
            picked: codes.contains(l.code),
          ),
      ],
    );
    return ack;
  }

  @override
  Future<Reply> loadTasteArtists({required String commandId}) async =>
      f._findTasteArtists('');

  @override
  Future<Reply> searchTasteArtists({
    required String commandId,
    required String query,
  }) async => f._findTasteArtists(query.trim());

  @override
  Future<Reply> setTasteArtist({
    required String commandId,
    required String artistId,
    required bool on,
  }) async {
    final t = f.taste.current;
    final a = [
      ...t.artists,
      ...t.pickedArtists,
    ].where((a) => a.artistId == artistId).firstOrNull;
    if (a == null) return invalid;
    TasteArtist mark(TasteArtist a, bool picked) => (
      artistId: a.artistId,
      name: a.name,
      artwork: a.artwork,
      picked: picked,
    );
    f._setTaste(
      artists: [
        for (final x in t.artists) x.artistId == artistId ? mark(x, on) : x,
      ],
      pickedArtists: [
        ...t.pickedArtists.where((x) => x.artistId != artistId),
        if (on) mark(a, true),
      ],
    );
    return ack;
  }

  @override
  Future<Reply> finishTasteSetup({required String commandId}) async {
    f._setTaste(status: TasteStatus.done);
    return loadHome(commandId: commandId);
  }

  @override
  Future<Reply> skipTasteSetup({required String commandId}) async {
    if (f.taste.current.status == TasteStatus.needed) {
      f._setTaste(status: TasteStatus.skipped);
    }
    return ack;
  }

  @override
  Future<Reply> startMoment({
    required String commandId,
    required String text,
  }) async {
    if (FakeAppApi._understand(text).isEmpty) return invalid;
    return f._startMoment(
      f._newMoment(MomentStatus.on, text: text.trim()),
      samples.where(f._available).toList(),
    );
  }

  @override
  Future<Reply> startMomentFromSongs({
    required String commandId,
    required List<String> trackIds,
  }) async {
    final picks = [for (final id in trackIds) ?track(id)];
    if (picks.length != trackIds.length) return invalid;
    return f._startMoment(f._newMoment(MomentStatus.on, picks: picks), [
      ...picks,
      if (picks.isNotEmpty)
        for (final t in samples)
          if (f._available(t) && !trackIds.contains(t.trackId)) t,
    ]);
  }

  @override
  Future<Reply> stopMoment({required String commandId}) async {
    if (f.moment.current.status == MomentStatus.starting) {
      final gate = f.momentGate;
      f.momentGate = null;
      if (gate != null && !gate.isCompleted)
        gate.complete(const Rejected(ErrorCode.cancelled));
      final prior = f._priorMoment;
      f._priorMoment = null;
      if (prior == null || prior.status != MomentStatus.on) {
        f.showMomentStatus(MomentStatus.off);
        return ack;
      }
      f._moment.emit(prior);
    }
    if (f.moment.current.status != MomentStatus.on) return ack;
    final at = q.currentIndex;
    f._edit([
      if (at >= 0 && at < q.entries.length) q.entries[at],
      for (final t in f._beforeMoment) f._make(t),
    ]);
    f._forgetMomentDislikes();
    f._moment.emit(f._newMoment(MomentStatus.off));
    return ack;
  }

  @override
  Future<Reply> previewMoment({
    required String commandId,
    required String text,
  }) async {
    final m = f.moment.current;
    f._moment.emit((
      status: m.status,
      text: m.text,
      understood: m.understood,
      loose: m.loose,
      picks: m.picks,
      examples: m.examples,
      preview: FakeAppApi._understand(text),
      error: m.error,
    ));
    return ack;
  }

  @override
  Future<Reply> loadExplore({
    required String commandId,
    required String section,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> openArtist({
    required String commandId,
    required String artistId,
  }) async {
    return f.artist(artistId).current == null
        ? const Rejected(ErrorCode.not_found)
        : ack;
  }

  @override
  Future<Reply> openAlbum({
    required String commandId,
    required String albumId,
  }) async {
    return f.album(albumId).current == null
        ? const Rejected(ErrorCode.not_found)
        : ack;
  }

  @override
  Future<Reply> openPlaylist({
    required String commandId,
    required String playlistId,
  }) async {
    return f.playlist(playlistId).current == null
        ? const Rejected(ErrorCode.not_found)
        : ack;
  }

  @override
  Future<Reply> openTrackDetails({
    required String commandId,
    required String trackId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> chooseVersion({
    required String commandId,
    required String trackId,
    required String versionTrackId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> correctIdentity({
    required String commandId,
    required String trackId,
    required String recordingId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setTrim({
    required String commandId,
    required String trackId,
    int? startMs,
    int? endMs,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> clearTrim({
    required String commandId,
    required String trackId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> shareLink({
    required String commandId,
    required String trackId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> createPlaylist({
    required String commandId,
    required String name,
    String? folderId,
    List<String> trackIds = const [],
  }) async {
    if (name.trim().isEmpty) return invalid;
    final songs = [for (final id in trackIds) ?track(id)];
    if (songs.length != trackIds.length) return invalid;
    final list = f.makeList(name, songs);
    f.insert(list);
    return Ack(createdId: list.playlistId);
  }

  @override
  Future<Reply> renamePlaylist({
    required String commandId,
    required String id,
    required String name,
    required int expectedRevision,
  }) async {
    if (id == offlineLibraryId) return invalid;
    return f._editPlaylist(
      id,
      expectedRevision,
      (p) => name.trim().isEmpty
          ? null
          : FakeAppApi._changed(p, title: name.trim()),
    );
  }

  @override
  Future<Reply> setPlaylistDescription({
    required String commandId,
    required String id,
    required String text,
    required int expectedRevision,
  }) async {
    if (id == offlineLibraryId) return invalid;
    return f._editPlaylist(
      id,
      expectedRevision,
      (p) => FakeAppApi._changed(p, description: text.trim()),
    );
  }

  @override
  Future<Reply> deletePlaylist({
    required String commandId,
    required String id,
    required int expectedRevision,
  }) async {
    if (id == offlineLibraryId) return invalid;
    Playlist? gone;
    final r = f._editPlaylist(id, expectedRevision, (p) => gone = p);
    if (gone case final p?) {
      f._setPlaylists([
        for (final x in f.library.current.playlists)
          if (x.playlistId != id) x,
      ]);
      f._playlist[id]?.emit(null);
      final noticeId = 'deleted-${f._serial++}';
      f._deleted[noticeId] = p;
      f._notices.emit([
        ...f.notices.current,
        (
          noticeId: noticeId,
          kind: 'undo',
          textCode: 'Deleted “${p.title}”',
          relatedIds: [id],
          expiresAt: DateTime.now().millisecondsSinceEpoch + 10000,
        ),
      ]);
    }
    return r;
  }

  @override
  Future<Reply> addToPlaylist({
    required String commandId,
    required String id,
    required List<String> trackIds,
    required int expectedRevision,
  }) async {
    if (id == offlineLibraryId) return invalid;
    final songs = [for (final t in trackIds) ?track(t)];
    return f._editPlaylist(
      id,
      expectedRevision,
      (p) => songs.length != trackIds.length
          ? null
          : FakeAppApi._changed(
              p,
              entries: [
                ...p.entries,
                for (final t in songs) (entryId: 'pe${f._serial++}', track: t),
              ],
            ),
    );
  }

  @override
  Future<Reply> removeFromPlaylist({
    required String commandId,
    required String id,
    required List<String> entryIds,
    required int expectedRevision,
  }) async {
    return f._arrange(
      id,
      expectedRevision,
      (c, r) => c.removeEntries(
        commandId: commandId,
        expectedRevision: r,
        entryIds: entryIds,
      ),
    );
  }

  @override
  Future<Reply> movePlaylistEntry({
    required String commandId,
    required String id,
    required String entryId,
    required int toIndex,
    required int expectedRevision,
  }) async {
    return movePlaylistEntries(
      commandId: commandId,
      id: id,
      entryIds: [entryId],
      toIndex: toIndex,
      expectedRevision: expectedRevision,
    );
  }

  @override
  Future<Reply> movePlaylistEntries({
    required String commandId,
    required String id,
    required List<String> entryIds,
    required int toIndex,
    required int expectedRevision,
  }) async {
    return f._arrange(
      id,
      expectedRevision,
      (c, r) => c.moveEntries(
        commandId: commandId,
        expectedRevision: r,
        entryIds: entryIds,
        toIndex: toIndex,
      ),
    );
  }

  @override
  Future<Reply> duplicatePlaylist({
    required String commandId,
    required String id,
    required int expectedRevision,
  }) async {
    final p = f.playlist(id).current;
    if (p == null) return const Rejected(ErrorCode.not_found);
    final copy = f.makeList(p.editable ? '${p.title} (copy)' : p.title, [
      for (final e in p.entries) e.track,
    ]);
    f.insert(
      FakeAppApi._changed(
        copy,
        groups: [
          for (final g in p.groups)
            (
              groupId: g.groupId,
              name: g.name,
              entryIds: [
                for (final (i, e) in p.entries.indexed)
                  if (g.entryIds.contains(e.entryId)) copy.entries[i].entryId,
              ],
            ),
        ],
      ),
    );
    return Ack(createdId: copy.playlistId);
  }

  @override
  Future<Reply> shufflePlaylistEntries({
    required String commandId,
    required String id,
    required List<String> entryIds,
    required int expectedRevision,
  }) => f._arrange(
    id,
    expectedRevision,
    (c, r) => c.shuffleEntries(
      commandId: commandId,
      expectedRevision: r,
      entryIds: entryIds,
    ),
  );

  @override
  Future<Reply> groupPlaylistEntries({
    required String commandId,
    required String id,
    required List<String> entryIds,
    required int expectedRevision,
  }) => f._arrange(
    id,
    expectedRevision,
    (c, r) => c.groupEntries(
      commandId: commandId,
      expectedRevision: r,
      entryIds: entryIds,
    ),
  );

  @override
  Future<Reply> ungroupPlaylistEntries({
    required String commandId,
    required String id,
    required String groupId,
    List<String>? entryIds,
    required int expectedRevision,
  }) => f._arrange(
    id,
    expectedRevision,
    (c, r) => c.ungroup(
      commandId: commandId,
      expectedRevision: r,
      groupId: groupId,
      entryIds: entryIds,
    ),
  );

  @override
  Future<Reply> renamePlaylistGroup({
    required String commandId,
    required String id,
    required String groupId,
    required String name,
    required int expectedRevision,
  }) => f._arrange(
    id,
    expectedRevision,
    (c, r) => c.renameGroup(
      commandId: commandId,
      expectedRevision: r,
      groupId: groupId,
      name: name,
    ),
  );

  @override
  Future<Reply> undoPlaylistEdit({
    required String commandId,
    required String id,
    required int expectedRevision,
  }) => f._arrange(
    id,
    expectedRevision,
    (c, r) => c.undoQueueEdit(commandId: commandId, expectedRevision: r),
  );

  /// The fake has no online playlists to open, so only previews that publish one
  /// through [FakeAppApi.playlist] can keep it.
  @override
  Future<Reply> addPlaylistToLibrary({
    required String commandId,
    required String playlistId,
  }) async {
    final p = f.playlist(playlistId).current;
    if (p == null) return const Rejected(ErrorCode.not_found);
    if (p.editable) return invalid;
    if (!f.library.current.playlists.contains(p)) f.insert(p);
    return ack;
  }

  @override
  Future<Reply> removePlaylistFromLibrary({
    required String commandId,
    required String playlistId,
  }) async {
    final all = f.library.current.playlists;
    final p = all.where((p) => p.playlistId == playlistId).firstOrNull;
    if (p == null) return const Rejected(ErrorCode.not_found);
    if (p.editable) return invalid;
    f._setPlaylists([
      for (final x in all)
        if (x != p) x,
    ]);
    return ack;
  }

  @override
  Future<Reply> createFolder({
    required String commandId,
    required String name,
    String? parentId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> renameFolder({
    required String commandId,
    required String folderId,
    required String name,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> deleteFolder({
    required String commandId,
    required String folderId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> moveToFolder({
    required String commandId,
    String? playlistId,
    String? folderId,
    String? parentId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> createTag({
    required String commandId,
    required String name,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> renameTag({
    required String commandId,
    required String tagId,
    required String name,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> deleteTag({
    required String commandId,
    required String tagId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> tag({
    required String commandId,
    required List<String> trackIds,
    required String tagId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> untag({
    required String commandId,
    required List<String> trackIds,
    required String tagId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> addToListenLater({
    required String commandId,
    required List<String> trackIds,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> removeFromListenLater({
    required String commandId,
    required List<String> trackIds,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> previewSmartPlaylist({
    required String commandId,
    required RuleGroup rules,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> createSmartPlaylist({
    required String commandId,
    required String name,
    required RuleGroup rules,
    required SmartOptions options,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> updateSmartPlaylist({
    required String commandId,
    required String id,
    required RuleGroup rules,
    required SmartOptions options,
    required int expectedRevision,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> refreshSmartPlaylist({
    required String commandId,
    required String id,
    required int expectedRevision,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> save({
    required String commandId,
    required String trackId,
  }) async {
    if (track(trackId) == null) return invalid;
    f._manual.add(trackId);
    f._downloads.emit(f._tiles());
    return ack;
  }

  @override
  Future<Reply> unsave({
    required String commandId,
    required String trackId,
  }) async {
    f._manual.remove(trackId);
    f._downloads.emit(f._tiles());
    return ack;
  }

  @override
  Future<Reply> cancelSave({
    required String commandId,
    required String trackId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> savePlaylist({
    required String commandId,
    required String playlistId,
  }) async {
    if (playlistId == offlineLibraryId) return invalid;
    f._pinned.add(playlistId);
    f._downloads.emit(f._tiles());
    return ack;
  }

  @override
  Future<Reply> unsavePlaylist({
    required String commandId,
    required String playlistId,
  }) async {
    if (playlistId == offlineLibraryId) return invalid;
    f._pinned.remove(playlistId);
    f._downloads.emit(f._tiles());
    return ack;
  }

  @override
  Future<Reply> retryMissing({
    required String commandId,
    required String playlistId,
  }) async {
    if (playlistId == offlineLibraryId) return invalid;
    f._missing.remove('t39');
    f._downloads.emit(f._tiles());
    return ack;
  }

  @override
  Future<Reply> setOfflineExtra({
    required String commandId,
    required ExtraKind kind,
    required bool on,
    required bool applyToExisting,
  }) async {
    final s = f.downloadSettings.current;
    if (!applyToExisting) {
      for (final i in f.downloads.current.tiles.first.items) {
        f.offlineExtras(i.track.trackId);
      }
    }
    f._downloadSettings.emit((
      quality: s.quality,
      wifiOnly: s.wifiOnly,
      storageLimit: s.storageLimit,
      extras: {...s.extras, kind: on},
    ));
    if (applyToExisting) {
      for (final entry in f._extra.entries) {
        entry.value.emit(f._extras(entry.key));
      }
    }
    return ack;
  }

  @override
  Future<Reply> setDownloadQuality({
    required String commandId,
    required Quality quality,
  }) async {
    final d = f.downloadSettings.current;
    f._downloadSettings.emit((
      quality: quality,
      wifiOnly: d.wifiOnly,
      storageLimit: d.storageLimit,
      extras: d.extras,
    ));
    f._downloads.emit(f._tiles());
    return ack;
  }

  @override
  Future<Reply> setDataSaver({
    required String commandId,
    required DataSaverMode mode,
  }) async {
    f._emitDataSaver(mode);
    return ack;
  }

  @override
  Future<Reply> setWifiOnly({
    required String commandId,
    required bool on,
  }) async {
    final d = f.downloadSettings.current;
    f._downloadSettings.emit((
      quality: d.quality,
      wifiOnly: on,
      storageLimit: d.storageLimit,
      extras: d.extras,
    ));
    f._downloads.emit(f._tiles());
    return ack;
  }

  @override
  Future<Reply> setStorageLimit({
    required String commandId,
    required int bytes,
  }) async {
    final d = f.downloadSettings.current;
    f._downloadSettings.emit((
      quality: d.quality,
      wifiOnly: d.wifiOnly,
      storageLimit: bytes,
      extras: d.extras,
    ));
    f._downloads.emit(f._tiles());
    return ack;
  }

  @override
  Future<Reply> clearTemporaryCache({required String commandId}) async {
    return unsupported;
  }

  @override
  Future<Reply> addLocalFolder({required String commandId}) async {
    final result = f.folderPickerResult;
    if (result is Rejected) return result;
    f.setLocalFolders([
      ...f.localFolders.current,
      (
        folderId: 'folder-${f._serial++}',
        displayLabel: 'Music',
        trackCount: 1,
        lastScan: null,
        scanning: false,
        progress: 1.0,
        errors: <String>[],
      ),
    ]);
    return ack;
  }

  @override
  Future<Reply> removeLocalFolder({
    required String commandId,
    required String folderId,
  }) async {
    f.setLocalFolders(
      f.localFolders.current.where((x) => x.folderId != folderId).toList(),
    );
    return ack;
  }

  @override
  Future<Reply> rescanLocalFolder({
    required String commandId,
    required String folderId,
  }) async {
    f.rescannedFolder = folderId;
    return ack;
  }

  @override
  Future<Reply> addServer({
    required String commandId,
    required String kind,
    required String address,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> signInServer({
    required String commandId,
    required String serverId,
    required String username,
    required String password,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> testServer({
    required String commandId,
    required String serverId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> removeServer({
    required String commandId,
    required String serverId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> saveToServer({
    required String commandId,
    required List<String> trackIds,
    required String serverId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> retryServerJob({
    required String commandId,
    required String jobId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> cancelServerJob({
    required String commandId,
    required String jobId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> previewImport({
    required String commandId,
    required String link,
    LinkKind? kindHint,
  }) async {
    final uri = Uri.tryParse(link.trim());
    if (uri == null ||
        uri.scheme != 'https' ||
        uri.host.isEmpty ||
        uri.userInfo.isNotEmpty)
      return invalid;
    if (uri.host.contains('spotify')) return unsupported;
    if (f.connectivity.current.state == Connection.offline)
      return const Rejected(ErrorCode.offline);
    final pl =
        kindHint == LinkKind.playlist ||
        kindHint == null &&
            (uri.path.contains('playlist') ||
                uri.queryParameters.containsKey('list'));
    final tracks = pl ? samples : [samples.first];
    final title = pl ? 'Evening drive' : tracks.first.title;
    f._preview.emit((
      previewId: commandId,
      linkType: pl ? LinkKind.playlist : LinkKind.song,
      source: 'Preview provider',
      title: title,
      artwork: tracks.first.artwork,
      owner: 'Mira Vale',
      itemCount: tracks.length,
      rows: [
        for (final t in tracks)
          (
            rowId: t.trackId,
            track: t,
            reason: t.reason,
            duplicate: t.trackId == 't2',
            proposedMatch: t.reason == null ? t : null,
            confidence: t.reason == null ? 1.0 : null,
            alternatives: <TrackView>[],
          ),
      ],
      suggestedLocalName: title,
    ));
    return Ack(createdId: commandId);
  }

  @override
  Future<Reply> chooseImportMatch({
    required String commandId,
    required String previewId,
    required String rowId,
    String? trackId,
    required bool skip,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> addImportToLibrary({
    required String commandId,
    required String previewId,
    required String localName,
  }) async {
    final p = f.importPreview.current;
    if (p == null || p.previewId != previewId || localName.trim().isEmpty)
      return invalid;
    final list = f.makeList(
      localName,
      p.rows.map((r) => r.track).toList(),
      owner: p.source,
    );
    f.insert(list);
    f._preview.emit(null);
    return Ack(createdId: list.playlistId);
  }

  @override
  Future<Reply> refreshImport({
    required String commandId,
    required String playlistId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> startHistoryImport({
    required String commandId,
    required String source,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> chooseHistoryMatch({
    required String commandId,
    required String importId,
    required String rowId,
    String? trackId,
    required bool skip,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> finishHistoryImport({
    required String commandId,
    required String importId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> undoHistoryImport({
    required String commandId,
    required String importId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> loadMoreHistory({required String commandId}) async {
    return unsupported;
  }

  @override
  Future<Reply> removeHistoryEvent({
    required String commandId,
    required String eventId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> clearHistory({
    required String commandId,
    required String range,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setHistorySync({
    required String commandId,
    required bool on,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> savePassage({
    required String commandId,
    required String trackId,
    required int startMs,
    required int endMs,
    required PassageKind kind,
    required Set<FavouriteTag> tags,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> updatePassage({
    required String commandId,
    required String passageId,
    required int startMs,
    required int endMs,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> removePassage({
    required String commandId,
    required String passageId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> previewPassage({
    required String commandId,
    required String trackId,
    required int startMs,
    required int endMs,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setPulseMode({
    required String commandId,
    required PulseMode mode,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setPulsePeriodic({
    required String commandId,
    required int cycleS,
    required double depthDb,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> allowFavouritesAsPulseCues({
    required String commandId,
    required bool on,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setLift({required String commandId, required bool on}) async {
    return unsupported;
  }

  @override
  Future<Reply> setLiftLevels({
    required String commandId,
    required double baselineReductionDb,
    required double rampS,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setCadence({
    required String commandId,
    required bool match,
    int? spm,
    required String source,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setTempoMultiplier({
    required String commandId,
    required String multiplier,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> saveIntervalSchedule({
    required String commandId,
    required Schedule schedule,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> deleteIntervalSchedule({
    required String commandId,
    required String id,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> startIntervals({
    required String commandId,
    required String scheduleId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> stopIntervals({required String commandId}) async {
    return unsupported;
  }

  @override
  Future<Reply> planWorkoutQueue({
    required String commandId,
    required String scheduleId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setEq({
    required String commandId,
    required bool enabled,
  }) async {
    return f._tune(enabled: enabled, bypass: false);
  }

  @override
  Future<Reply> selectEqPreset({
    required String commandId,
    required String name,
  }) async {
    if (!f._profiles.containsKey(name)) return invalid;
    return f._tune(
      enabled: true,
      name: name,
      bands: f._profiles[name],
      bypass: false,
    );
  }

  @override
  Future<Reply> setEqBand({
    required String commandId,
    required int index,
    required double gainDb,
  }) async {
    if (index < 0 ||
        index > 9 ||
        !gainDb.isFinite ||
        gainDb.abs() > 12 ||
        gainDb * 2 != (gainDb * 2).round())
      return invalid;
    final bands = [...f.eq.current.bandGains];
    bands[index] = gainDb;
    return f._tune(enabled: true, name: 'Custom', bands: bands, bypass: false);
  }

  @override
  Future<Reply> saveCustomEq({required String commandId}) async {
    f._profiles['Custom'] = [...f.eq.current.bandGains];
    return f._tune(name: 'Custom');
  }

  @override
  Future<Reply> setPreamp({
    required String commandId,
    required double db,
  }) async {
    if (!db.isFinite || db > 0 || db < -12) return invalid;
    return f._tune(preamp: db);
  }

  @override
  Future<Reply> setAutoHeadroom({
    required String commandId,
    required bool on,
  }) async {
    return f._tune(headroom: on);
  }

  @override
  Future<Reply> setEqBypass({
    required String commandId,
    required bool on,
  }) async {
    return f._tune(bypass: on && f.eq.current.enabled);
  }

  @override
  Future<Reply> assignEqToOutput({
    required String commandId,
    required String outputId,
    required String profile,
  }) async {
    final s = f.outputs.current;
    if (outputId != s.selected) return invalid;
    // Empty: back to the shared curve, which the fake doesn't keep apart.
    final shown = profile.isEmpty ? f.eq.current.activeProfile : profile;
    if (!f._profiles.containsKey(shown) &&
        shown != f.eq.current.activeProfile) {
      return invalid;
    }
    f._outputs.emit((
      selected: s.selected,
      available: [
        for (final o in s.available)
          if (o.id == outputId)
            (id: o.id, name: o.name, kind: o.kind, eqProfile: shown)
          else
            o,
      ],
    ));
    return f._tune(
      output: profile,
      name: shown,
      bands: f._profiles[shown],
      bypass: false,
    );
  }

  @override
  Future<Reply> searchAutoEq({
    required String commandId,
    required String query,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> applyAutoEq({
    required String commandId,
    required String profileId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> searchHeadphones({
    required String commandId,
    required String query,
  }) async {
    final c = f.tuningChoices.current;
    f.headphoneSearches++;
    if (f.headphoneSearchError case final Reply error) return error;
    final words = query.toLowerCase().split(' ');
    f._tuningChoices.emit((
      query: query,
      results: [
        if (query.trim().isNotEmpty)
          for (final h in FakeAppApi._headphones)
            if (words.every(h.name.toLowerCase().contains)) h,
      ],
      guesses: c.guesses,
      suggestions: c.suggestions,
      loading: f._suggesting,
    ));
    return ack;
  }

  @override
  Future<Reply> loadTuningSuggestions({
    required String commandId,
    String? device,
    HeadphoneForm form = HeadphoneForm.inEar,
  }) async {
    f.suggestionRequests.add((device: device, form: form));
    final gate = f.suggestionGate;
    if (gate != null) {
      final request = f.suggestionRequests.length;
      final before = f.tuningChoices.current;
      f._suggesting = true;
      f._tuningChoices.emit((
        query: before.query,
        results: before.results,
        guesses: before.guesses,
        suggestions: const <HeadphoneSuggestion>[],
        loading: true,
      ));
      final reply = await gate.future;
      if (request != f.suggestionRequests.length)
        return const Rejected(ErrorCode.cancelled);
      if (reply is Rejected) {
        f._suggesting = false;
        final now = f.tuningChoices.current;
        f._tuningChoices.emit((
          query: now.query,
          results: now.results,
          guesses: now.guesses,
          suggestions: const <HeadphoneSuggestion>[],
          loading: false,
        ));
        return reply;
      }
    }
    f._suggesting = false;
    final c = f.tuningChoices.current;
    final known = device != null;
    f._tuningChoices.emit((
      query: c.query,
      results: c.results,
      guesses: c.guesses,
      suggestions: [
        (
          name: 'Reference Open',
          beforeDb: known ? 2.8 : null,
          afterDb: known ? 0.3 : null,
          bassLimited: false,
        ),
        (
          name: 'Reference Bass',
          beforeDb: known ? 5.4 : null,
          afterDb: known ? 2.1 : null,
          bassLimited: known,
        ),
      ],
      loading: false,
    ));
    return ack;
  }

  @override
  Future<Reply> applyTuning({
    required String commandId,
    String? device,
    String? target,
    bool mine = false,
  }) async {
    final t = f.tuning.current;
    if (device == null && t.current?.estimate != true) return invalid;
    if (device != null && mine && !t.hasTaste) return invalid;
    f._savedTunings[t.mode] = (
      estimate: device == null,
      device: device,
      target: mine ? null : target,
      mine: mine || (device == null && target == null),
      sources: device == null ? const [] : const ['Sample measurements'],
      beforeDb: device == null ? null : 2.8,
      afterDb: device == null ? null : 0.3,
      bassLimited: target == 'Reference Bass',
    );
    return f._setTuning(enabled: true);
  }

  @override
  Future<Reply> setTuningEnabled({
    required String commandId,
    required bool on,
  }) async => f._setTuning(enabled: on);

  @override
  Future<Reply> setTuningMode({
    required String commandId,
    required TuningMode mode,
  }) async => f._setTuning(mode: mode);

  @override
  Future<Reply> compareTuning({
    required String commandId,
    required bool original,
  }) async {
    final t = f.tuning.current;
    return f._setTuning(comparing: original && t.enabled && t.current != null);
  }

  @override
  Future<Reply> removeTuning({required String commandId}) async {
    f._savedTunings.remove(f.tuning.current.mode);
    return f._setTuning(enabled: f._savedTunings.isEmpty ? false : null);
  }

  static const _testRounds = 19;
  static TuningTest _round(int n, [TuningSide side = TuningSide.a]) => (
    round: n,
    rounds: _testRounds,
    focus: n < _testRounds - 3
        ? TuningFocus.values[n % 4]
        : TuningFocus.finalCheck,
    side: side,
  );

  @override
  Future<Reply> startTuningTest({required String commandId}) async =>
      f._setTuning(test: _round(0));

  @override
  Future<Reply> playTuningTestSide({
    required String commandId,
    required TuningSide side,
  }) async {
    final t = f.tuning.current.test;
    if (t == null || f.testInterrupted.current) return invalid;
    return f._setTuning(test: _round(t.round, side));
  }

  @override
  Future<Reply> answerTuningTest({
    required String commandId,
    required TuningAnswer answer,
  }) async {
    final t = f.tuning.current.test;
    if (t == null || f.testInterrupted.current) return invalid;
    if (t.round + 1 < _testRounds) {
      return f._setTuning(test: _round(t.round + 1));
    }
    // In the fake, side B of the last round is the new tuning.
    if (answer != TuningAnswer.b) return f._setTuning(lastTestApplied: false);
    final device = f.tuning.current.current?.device;
    f._savedTunings[f.tuning.current.mode] = (
      estimate: device == null,
      device: device,
      target: null,
      mine: true,
      sources: const [],
      beforeDb: null,
      afterDb: null,
      bassLimited: false,
    );
    return f._setTuning(enabled: true, lastTestApplied: true);
  }

  @override
  Future<Reply> undoTuningTestAnswer({required String commandId}) async {
    final t = f.tuning.current.test;
    if (t == null) return invalid;
    return f._setTuning(test: _round(t.round > 0 ? t.round - 1 : 0));
  }

  @override
  Future<Reply> cancelTuningTest({required String commandId}) async {
    f._testInterrupted.emit(false);
    return f._setTuning();
  }

  @override
  Future<Reply> setTuningSpeaker({
    required String commandId,
    required bool speaker,
  }) async => f._setTuning(speaker: speaker);

  Reply _hearingStep(
    int? step, {
    int beep = 1,
    bool volume = false,
    bool changed = false,
    bool saved = false,
  }) {
    f._hearing.emit((
      saved: saved || f.hearing.current.saved,
      enabled: saved || f.hearing.current.enabled,
      step: step,
      steps: FakeAppApi._hearingSteps,
      beep: step == null || volume ? 0 : beep,
      progress: step == null || volume
          ? 0
          : (step + (beep - 1) / f.hearingBeeps) / FakeAppApi._hearingSteps,
      playing: false,
      settingVolume: volume,
      volumeChanged: changed,
      phoneVolume: step == null ? null : 0.5,
      rightEar: (step ?? 0) >= FakeAppApi._hearingSteps ~/ 2,
      helps: saved ? true : null,
      largeDifference: false,
      problem: null,
    ));
    return ack;
  }

  @override
  Future<Reply> startHearingCheck({required String commandId}) async =>
      _startHearing();

  Reply _startHearing() {
    if (f.tuning.current.speaker) return invalid;
    f._state(Status.paused);
    return _hearingStep(0, volume: f.hearingVolumeStep);
  }

  @override
  Future<Reply> replayHearingBeep({required String commandId}) async {
    if (f.hearing.current.step == null) return invalid;
    f._testInterrupted.emit(false);
    return ack;
  }

  /// In the fake, `hearingBeeps` answers finish a pitch.
  @override
  Future<Reply> answerHearingCheck({
    required String commandId,
    required bool heard,
  }) async {
    final step = f.hearing.current.step;
    if (step == null || f.testInterrupted.current) return invalid;
    if (f.hearing.current.settingVolume) return _hearingStep(0, volume: !heard);
    final beep = f.hearing.current.beep;
    if (beep < f.hearingBeeps) return _hearingStep(step, beep: beep + 1);
    return step + 1 < FakeAppApi._hearingSteps
        ? _hearingStep(step + 1)
        : _hearingStep(null, saved: true);
  }

  @override
  Future<Reply> cancelHearingCheck({required String commandId}) async {
    f._testInterrupted.emit(false);
    return _hearingStep(null);
  }

  @override
  Future<Reply> setHearingHelp({
    required String commandId,
    required bool on,
  }) async {
    final h = f.hearing.current;
    f._hearing.emit((
      saved: h.saved,
      enabled: on && h.saved,
      step: h.step,
      steps: h.steps,
      beep: h.beep,
      progress: h.progress,
      playing: h.playing,
      settingVolume: h.settingVolume,
      volumeChanged: h.volumeChanged,
      phoneVolume: h.phoneVolume,
      rightEar: h.rightEar,
      helps: h.helps,
      largeDifference: h.largeDifference,
      problem: h.problem,
    ));
    return ack;
  }

  @override
  Future<Reply> removeHearingCheck({required String commandId}) async {
    f._hearing.emit(FakeAppApi._noHearing);
    return ack;
  }

  @override
  Future<Reply> setLoudnessWarnings({
    required String commandId,
    required bool on,
    required double limitDb,
  }) async {
    final l = f.loudness.current;
    f._loudness.emit((
      on: on,
      limitDb: limitDb.clamp(75, 100),
      levelDb: l.levelDb,
      weekShare: l.weekShare,
      warning: null,
    ));
    return ack;
  }

  @override
  Future<Reply> dismissLoudnessWarning({required String commandId}) async {
    final l = f.loudness.current;
    f._loudness.emit((
      on: l.on,
      limitDb: l.limitDb,
      levelDb: l.levelDb,
      weekShare: l.weekShare,
      warning: null,
    ));
    return ack;
  }

  @override
  Future<Reply> like({
    required String commandId,
    required String trackId,
  }) async {
    final t = track(trackId);
    if (t == null) return invalid;
    f._disliked.emit({...f.dislikedTracks.current}..remove(trackId));
    return f._like(t, true);
  }

  @override
  Future<Reply> unlike({
    required String commandId,
    required String trackId,
  }) async {
    final t = track(trackId);
    if (t == null) return invalid;
    return f._like(t, false);
  }

  @override
  Future<Reply> dislike({
    required String commandId,
    required String trackId,
  }) async {
    final t = track(trackId);
    if (t == null) return invalid;
    if (f.moment.current.status == MomentStatus.on) {
      f._momentDislikes.add(trackId);
    } else if (t.liked) {
      f._like(t, false);
    }
    f._disliked.emit({...f.dislikedTracks.current, trackId});
    f._unsuggest(trackId);
    f._takeOffHome(trackId, (row) => row != 'me:recent' && row != 'me:liked');
    return ack;
  }

  @override
  Future<Reply> undislike({
    required String commandId,
    required String trackId,
  }) async {
    f._disliked.emit({...f.dislikedTracks.current}..remove(trackId));
    return ack;
  }

  @override
  Future<Reply> likeAspect({
    required String commandId,
    String? trackId,
    String? passageId,
    required FavouriteTag aspect,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> notNow({
    required String commandId,
    required String trackId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> blockArtist({
    required String commandId,
    required String artistId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> blockTrack({
    required String commandId,
    required String trackId,
  }) async {
    if (track(trackId) == null) return invalid;
    f._blockedTracks.putIfAbsent(
      trackId,
      () => DateTime.now().millisecondsSinceEpoch,
    );
    f._showBlocks();
    f._unsuggest(trackId);
    f._takeOffHome(trackId, (row) => row != 'me:liked');
    return Ack(createdId: 'block-$trackId');
  }

  @override
  Future<Reply> unblock({
    required String commandId,
    required String blockId,
  }) async {
    final id = blockId.replaceFirst('block-', '');
    if (f._blockedTracks.remove(id) == null) {
      return const Rejected(ErrorCode.not_found);
    }
    f._showBlocks();
    return ack;
  }

  @override
  Future<Reply> undoFeedback({
    required String commandId,
    required String feedbackId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setRecommendationSource({
    required String commandId,
    required String sourceId,
    required bool on,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> pauseLearning({
    required String commandId,
    required bool on,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> resetLearning({
    required String commandId,
    required String scope,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setLyricsOffset({
    required String commandId,
    required String trackId,
    required int ms,
  }) async {
    final read = f._lines(trackId);
    final v = read.current;
    read.emit((
      plain: v.plain,
      lines: v.lines,
      sourceLabel: v.sourceLabel,
      offsetMs: ms,
    ));
    return ack;
  }

  @override
  Future<Reply> setLyricsSecondLine({
    required String commandId,
    required SecondLine secondLine,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setPrivateMode({
    required String commandId,
    required bool on,
  }) async {
    final s = f.session.current;
    f._session.emit((
      privateMode: on,
      outsideRequests: s.outsideRequests,
      sleepTimer: s.sleepTimer,
      familiarPercent: s.familiarPercent,
      sleepTimerRemaining: s.sleepTimerRemaining,
    ));
    return ack;
  }

  @override
  Future<Reply> setMixRatio({
    required String commandId,
    required int familiarPercent,
  }) async {
    if (familiarPercent < 0 || familiarPercent > 100) return invalid;
    final s = f.session.current;
    f._session.emit((
      privateMode: s.privateMode,
      outsideRequests: s.outsideRequests,
      sleepTimer: s.sleepTimer,
      familiarPercent: familiarPercent,
      sleepTimerRemaining: s.sleepTimerRemaining,
    ));
    return ack;
  }

  @override
  Future<Reply> setSleepTimer({
    required String commandId,
    required SleepTimer timer,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> undo({
    required String commandId,
    required String noticeId,
  }) async {
    final p = f._deleted.remove(noticeId);
    if (p == null) return const Rejected(ErrorCode.not_found);
    f.insert(p);
    return dismiss(commandId: commandId, noticeId: noticeId);
  }

  @override
  Future<Reply> dismiss({
    required String commandId,
    required String noticeId,
  }) async {
    f._notices.emit([
      for (final n in f.notices.current)
        if (n.noticeId != noticeId) n,
    ]);
    return ack;
  }

  @override
  Future<Reply> connectScrobbler({
    required String commandId,
    required String service,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> disconnectScrobbler({
    required String commandId,
    required String service,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setScrobbling({
    required String commandId,
    required String service,
    required bool on,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> startPairing({required String commandId}) async {
    return unsupported;
  }

  @override
  Future<Reply> confirmPairing({
    required String commandId,
    required String code,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> revokeDevice({
    required String commandId,
    required String deviceId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> controlDevice({
    required String commandId,
    String? deviceId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> handoff({
    required String commandId,
    required String deviceId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> castTo({
    required String commandId,
    required String receiverId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> stopCasting({required String commandId}) async {
    return unsupported;
  }

  @override
  Future<Reply> setScriptDisplay({
    required String commandId,
    required String mode,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setTranslationLanguage({
    required String commandId,
    required String code,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setCrashReports({
    required String commandId,
    required bool on,
  }) async {
    final s = f.settings.current;
    f._settings.emit((
      scriptDisplay: s.scriptDisplay,
      translationLanguage: s.translationLanguage,
      crashReports: on,
      scrobblingSummary: s.scrobblingSummary,
      discordStatus: s.discordStatus,
      startupBehaviour: s.startupBehaviour,
      language: s.language,
    ));
    return ack;
  }

  @override
  Future<Reply> setAppLanguage({
    required String commandId,
    required String code,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setFeature({
    required String commandId,
    required String id,
    required bool on,
  }) async {
    final features = f.features.current;
    if (!features.any((feature) => feature.id == id)) return unsupported;
    f.setFeatures([
      for (final feature in features)
        if (feature.id != id)
          feature
        else
          (
            id: id,
            name: feature.name,
            on: on,
            milestone: feature.milestone,
            description: feature.description,
          ),
    ]);
    return ack;
  }

  @override
  Future<Reply> setPluginEnabled({
    required String commandId,
    required String moduleId,
    required bool on,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setUpdateChannel({
    required String commandId,
    required String channel,
  }) async {
    if (f.appUpdate.current.state == 'unsupported') return unsupported;
    if (channel != 'stable' && channel != 'beta') return invalid;
    f.setAppUpdate('up_to_date', channel: channel);
    return ack;
  }

  @override
  Future<Reply> checkForUpdate({required String commandId}) async {
    if (f.appUpdate.current.state == 'unsupported') return unsupported;
    f.updateChecks++;
    f.setAppUpdate(
      'available',
      version: '0.2.0',
      notes: 'Improved playback and search.',
    );
    return ack;
  }

  @override
  Future<Reply> openUpdate({required String commandId}) async {
    final u = f.appUpdate.current;
    if (u.state == 'unsupported') return unsupported;
    if (u.state != 'available' && u.state != 'ready') return invalid;
    f.updateOpens++;
    if (u.state == 'available')
      f.setAppUpdate(
        'downloading',
        version: u.availableVersion,
        notes: u.notes,
      );
    return ack;
  }

  @override
  Future<Reply> updateHelpers({required String commandId}) async {
    return unsupported;
  }

  @override
  Future<Reply> openSystemSetting({
    required String commandId,
    required String setting,
  }) async {
    if (setting != 'localFiles') return unsupported;
    f.openedSetting = setting;
    return ack;
  }

  @override
  Future<Reply> exportBackup({required String commandId}) async {
    return unsupported;
  }

  @override
  Future<Reply> restoreBackup({required String commandId}) async {
    return unsupported;
  }

  @override
  Future<Reply> runDiagnostics({required String commandId}) async {
    if (f.diagnostics.current is Unsupported) return unsupported;
    f.diagnosticRuns++;
    return ack;
  }

  @override
  Future<Reply> exportDiagnostics({required String commandId}) async {
    if (f.diagnostics.current is Unsupported) return unsupported;
    f.diagnosticExports++;
    return f.diagnosticExportResult;
  }

  @override
  Future<Reply> setWindowMode({
    required String commandId,
    required String mode,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setUiPref({
    required String commandId,
    required String key,
    required Object value,
  }) async {
    f._uiPrefs.emit(Map.unmodifiable({...f.uiPrefs.current, key: value}));
    return ack;
  }

  @override
  Future<Reply> removeUiPref({
    required String commandId,
    required String key,
  }) async {
    f._uiPrefs.emit(Map.unmodifiable({...f.uiPrefs.current}..remove(key)));
    return ack;
  }
}
