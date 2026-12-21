import 'dart:async';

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
  artists: [artist],
  album: album,
  artwork: SampleArt(const [5, 2, 6, 0, 1, 3, 7, 4][id]),
  durationMs: 222000 - id * 3700,
  sourceLabel: id == 2 ? 'Local' : 'Luma Radio',
  versionLabel: version,
  availability: id == 7 ? Availability.unavailable : Availability.available,
  reason: id == 7 ? 'Release removed' : null,
  offlineState: id == 2 ? OfflineState.ready : null,
  liked: false,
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
          'EQ': null,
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
  late final _home = _value<List<Shelf>>(<Shelf>[
    (
      shelfId: 'mix',
      kind: 'mixes',
      title: 'Made for you',
      items: samples,
      loading: false,
      error: null,
    ),
  ]);
  @override
  Read<List<Shelf>> get home => _home;
  late final _explore = _value<List<Shelf>>(home.current);
  @override
  Read<List<Shelf>> get explore => _explore;
  late final _recentSearches = _value<List<String>>(<String>[]);
  @override
  Read<List<String>> get recentSearches => _recentSearches;
  final _artist = <String, _Value<Artist?>>{};
  @override
  Read<Artist?> artist(String artistId) => _artist.putIfAbsent(
    artistId,
    () => _value<Artist?>((
      name: samples.first.artists.first,
      romanizedName: null,
      artwork: samples.first.artwork,
      topTracks: [samples.first],
      albums: ['Monsoon Radio'],
      singles: [],
      appearsOn: [],
      relatedArtists: [],
      blocked: false,
    )),
  );
  final _album = <String, _Value<Album?>>{};
  @override
  Read<Album?> album(String albumId) => _album.putIfAbsent(
    albumId,
    () => _value<Album?>((
      title: 'Monsoon Radio',
      artists: samples.first.artists,
      year: 2026,
      filmYear: null,
      artwork: samples.first.artwork,
      tracks: [samples.first],
      totalDuration: 222000,
      offlineState: null,
    )),
  );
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
        state: 'up to date',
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
  late final _features = _value<List<Feature>>(<Feature>[]);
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
              DateTime lastRefreshed,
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
        DateTime lastRefreshed,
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
              DateTime lastRefreshed,
              Map<String, int> missingValues,
            })
          >
        >(
          const Unsupported<
            ({
              RuleGroup rules,
              SmartOptions options,
              DateTime lastRefreshed,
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
            Duration artistCooldown,
            Duration trackCooldown,
            bool targetRelaxed,
          })
        >
      >(
        const Unsupported<
          ({
            int familiarPercent,
            Map<String, bool> sources,
            bool learningPaused,
            Duration artistCooldown,
            Duration trackCooldown,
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
        Duration artistCooldown,
        Duration trackCooldown,
        bool targetRelaxed,
      })
    >
  >
  get recommendation => _recommendation;
  late final _blocks =
      _value<
        AvailabilityResult<
          List<({String blockId, String target, DateTime createdAt})>
        >
      >(
        const Unsupported<
          List<({String blockId, String target, DateTime createdAt})>
        >(),
      );
  @override
  Read<
    AvailabilityResult<
      List<({String blockId, String target, DateTime createdAt})>
    >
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
              DateTime at,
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
              DateTime at,
            })
          >
        >(),
      );
  @override
  Read<
    AvailabilityResult<
      List<
        ({
          String feedbackId,
          String kind,
          String target,
          String aspect,
          DateTime at,
        })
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
          ({String state, String? code, DateTime? expiresAt, String? reason})
        >
      >(
        const Unsupported<
          ({String state, String? code, DateTime? expiresAt, String? reason})
        >(),
      );
  @override
  Read<
    AvailabilityResult<
      ({String state, String? code, DateTime? expiresAt, String? reason})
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
            DateTime lastSync,
            int pending,
            int resolved,
            List<String> recent,
            bool historySync,
          })
        >
      >(
        const Unsupported<
          ({
            DateTime lastSync,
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
        DateTime lastSync,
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
            DateTime? lastExport,
            String? label,
            String restoreState,
            String? reason,
          })
        >
      >(
        const Unsupported<
          ({
            DateTime? lastExport,
            String? label,
            String restoreState,
            String? reason,
          })
        >(),
      );
  @override
  Read<
    AvailabilityResult<
      ({
        DateTime? lastExport,
        String? label,
        String restoreState,
        String? reason,
      })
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
      artists: t.artists,
      singers: t.artists,
      composers: [],
      lyricists: [],
      album: t.album,
      year: null,
      language: null,
      genre: null,
      credits: [],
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
    sampledAt: DateTime.now(),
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
    ]),
    currentIndex: 0,
    repeat: (mode: RepeatMode.off, count: null),
    shuffle: Shuffle.off,
    playlistId: null,
    temporary: false,
    endBehaviour: EndBehaviour.continueRadio,
  ));
  @override
  Read<QueueView> get queue => _queue;
  late final _sources = _value<List<SourceStatus>>([
    (
      source: 'Luma Radio',
      browsingUp: true,
      audioUp: true,
      message: 'Available',
    ),
  ]);
  @override
  Read<List<SourceStatus>> get sources => _sources;
  late final _search = _value<SearchView>((
    query: '',
    items: _groups(''),
    sources: sources.current,
    loading: false,
    hasMore: false,
  ));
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
    lastChange: DateTime.now(),
  ));
  @override
  Read<Connectivity> get connectivity => _net;
  @override
  late final Read<Library> library = _value((
    playlists: <Playlist>[],
    folders: <Folder>[],
    likedSongs: <TrackView>[],
    localFiles: <TrackView>[samples[2]],
    serverLibraries: <String>[],
    listenLater: <TrackView>[],
    tags: <Tag>[],
  ));
  @override
  late final Read<Downloads> downloads = _value((
    tiles: <Tile>[],
    storageUsed: 0,
    storageLimit: 0,
  ));
  @override
  late final Read<ImportPreview?> importPreview = _value<ImportPreview?>(null);
  @override
  late final Read<Eq> eq = _value((
    enabled: false,
    activeProfile: 'Flat',
    bandGains: List<double>.filled(10, 0),
    preampDb: 0.0,
    autoHeadroom: true,
    bypass: false,
    perOutputProfile: 'Flat',
  ));
  late final _extra = _value<List<Extra>>([]);
  @override
  Read<List<Extra>> offlineExtras(String trackId) => _extra;
  late final _words = _value<Lyrics>((
    plain: null,
    lines: [],
    sourceLabel: '',
    offsetMs: 0,
  ));
  @override
  Read<Lyrics> lyrics(String trackId) => _words;
  @override
  late final Commands commands = _Commands(this);
  Timer? _delay, _lookup, _finish;
  bool _stale = false;
  void rejectNextEdit() {
    _stale = true;
  }

  void dispose() {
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
      lastChange: DateTime.now(),
    ));
    _sources.emit([
      (
        source: 'Luma Radio',
        browsingUp: !offline,
        audioUp: !offline,
        message: offline ? 'Offline' : 'Available',
      ),
    ]);
    _find(search.current.query);
  }

  List<List<TrackView>> _groups(String q) {
    final groups = <String, List<TrackView>>{};
    for (final t in samples) {
      if (connectivity.current.state == Connection.offline &&
          t.offlineState != OfflineState.ready)
        continue;
      groups.putIfAbsent(t.title, () => []).add(t);
    }
    return groups.values
        .where(
          (g) => g.any(
            (t) => [
              t.title,
              t.romanizedTitle ?? '',
              ...t.artists,
              t.album,
              t.versionLabel,
            ].join(' ').toLowerCase().contains(q.toLowerCase().trim()),
          ),
        )
        .toList();
  }

  void _find(String q) {
    _lookup?.cancel();
    void send(bool loading) => _search.emit((
      query: q,
      items: loading ? [] : _groups(q),
      sources: sources.current,
      loading: loading,
      hasMore: false,
    ));
    send(true);
    _lookup = Timer(const Duration(milliseconds: 240), () => send(false));
  }

  void _edit(
    List<Entry> rows, {
    int? index,
    Repeat? repeat,
    Shuffle? shuffle,
    String? playlistId,
    EndBehaviour? end,
  }) {
    final q = queue.current;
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
    ));
  }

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
                ? DateTime.now().difference(p.sampledAt).inMilliseconds
                : 0))
        .clamp(0, p.durationMs);
  }

  void _state(
    Status status, {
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
      sampledAt: DateTime.now(),
      durationMs: t?.durationMs ?? 0,
      volume: volume ?? p.volume,
      outputRouteName: route ?? p.outputRouteName,
      errorCode: null,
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
      return const Rejected(ErrorCode.unavailable);
    if (connectivity.current.state == Connection.offline &&
        e.track.offlineState != OfflineState.ready)
      return const Rejected(ErrorCode.offline);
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
      samples.where((t) => t.trackId == id).firstOrNull;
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
        return const Rejected(ErrorCode.unavailable);
      if (f.connectivity.current.state == Connection.offline &&
          t.offlineState != OfflineState.ready)
        return const Rejected(ErrorCode.offline);
      final i = q.entries.indexWhere((e) => e.track.trackId == trackId);
      if (i >= 0) return f._play(i);
      f._edit([...q.entries, f._make(t)]);
      return f._play(q.entries.length - 1);
    }
    return f._play(q.entries.indexWhere((e) => e.entryId == entryId));
  }

  @override
  Future<Reply> playCollection({
    required String commandId,
    required String kind,
    required String id,
    required int startIndex,
    required bool shuffle,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> pause({required String commandId}) async {
    f._state(Status.paused);
    return ack;
  }

  @override
  Future<Reply> resume({required String commandId}) async {
    f._state(
      Status.playing,
      ms: f.playback.current.status == Status.ended ? 0 : null,
    );
    return ack;
  }

  @override
  Future<Reply> seek({required String commandId, required int ms}) async {
    if (ms < 0 || ms > f.playback.current.durationMs) return invalid;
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

  @override
  Future<Reply> playNext({
    required String commandId,
    required int expectedRevision,
    required String trackId,
  }) async {
    return f._check(expectedRevision, (rows) {
      final t = track(trackId);
      if (t == null) return invalid;
      rows.insert(q.currentIndex + 1, f._make(t));
      f._edit(rows);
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
      f._edit(rows);
      return ack;
    });
  }

  @override
  Future<Reply> remove({
    required String commandId,
    required int expectedRevision,
    required String entryId,
  }) async {
    return f._check(expectedRevision, (rows) {
      final i = rows.indexWhere((e) => e.entryId == entryId);
      if (i < 0 || i == q.currentIndex) return invalid;
      rows.removeAt(i);
      f._edit(rows);
      return ack;
    });
  }

  @override
  Future<Reply> move({
    required String commandId,
    required int expectedRevision,
    required String entryId,
    required int toIndex,
  }) async {
    return f._check(expectedRevision, (rows) {
      final i = rows.indexWhere((e) => e.entryId == entryId);
      if (i < 0 || toIndex < 0 || toIndex >= rows.length) return invalid;
      rows.insert(toIndex, rows.removeAt(i));
      f._edit(rows);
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
      f._edit(rows);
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
      return ack;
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
    String? kind,
  }) async {
    f._find(query);
    return ack;
  }

  @override
  Future<Reply> loadMore({required String commandId}) async {
    return const Rejected(ErrorCode.not_found);
  }

  @override
  Future<Reply> openLink({
    required String commandId,
    required String text,
  }) async {
    return unsupported;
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
    return unsupported;
  }

  @override
  Future<Reply> refreshHome({required String commandId}) async {
    return unsupported;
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
    return unsupported;
  }

  @override
  Future<Reply> openAlbum({
    required String commandId,
    required String albumId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> openPlaylist({
    required String commandId,
    required String playlistId,
  }) async {
    return unsupported;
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
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> renamePlaylist({
    required String commandId,
    required String id,
    required String name,
    required int expectedRevision,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setPlaylistDescription({
    required String commandId,
    required String id,
    required String text,
    required int expectedRevision,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> deletePlaylist({
    required String commandId,
    required String id,
    required int expectedRevision,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> addToPlaylist({
    required String commandId,
    required String id,
    required List<String> trackIds,
    required int expectedRevision,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> removeFromPlaylist({
    required String commandId,
    required String id,
    required List<String> entryIds,
    required int expectedRevision,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> movePlaylistEntry({
    required String commandId,
    required String id,
    required String entryId,
    required int toIndex,
    required int expectedRevision,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> duplicatePlaylist({
    required String commandId,
    required String id,
    required int expectedRevision,
  }) async {
    return unsupported;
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
  Future<Reply> renameFolder({required String commandId}) async {
    return unsupported;
  }

  @override
  Future<Reply> deleteFolder({required String commandId}) async {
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
  Future<Reply> renameTag({required String commandId}) async {
    return unsupported;
  }

  @override
  Future<Reply> deleteTag({required String commandId}) async {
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
    return unsupported;
  }

  @override
  Future<Reply> unsave({
    required String commandId,
    required String trackId,
  }) async {
    return unsupported;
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
    return unsupported;
  }

  @override
  Future<Reply> unsavePlaylist({
    required String commandId,
    required String playlistId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> retryMissing({
    required String commandId,
    required String playlistId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setOfflineExtra({
    required String commandId,
    required ExtraKind kind,
    required bool on,
    required bool applyToExisting,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setDownloadQuality({
    required String commandId,
    required Quality quality,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setWifiOnly({
    required String commandId,
    required bool on,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setStorageLimit({
    required String commandId,
    required int bytes,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> clearTemporaryCache({required String commandId}) async {
    return unsupported;
  }

  @override
  Future<Reply> addLocalFolder({required String commandId}) async {
    return unsupported;
  }

  @override
  Future<Reply> removeLocalFolder({
    required String commandId,
    required String folderId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> rescanLocalFolder({
    required String commandId,
    required String folderId,
  }) async {
    return unsupported;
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
    return unsupported;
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
    return unsupported;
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
    return unsupported;
  }

  @override
  Future<Reply> selectEqPreset({
    required String commandId,
    required String name,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setEqBand({
    required String commandId,
    required int index,
    required double gainDb,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> saveCustomEq({required String commandId}) async {
    return unsupported;
  }

  @override
  Future<Reply> setPreamp({
    required String commandId,
    required double db,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setAutoHeadroom({
    required String commandId,
    required bool on,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> setEqBypass({
    required String commandId,
    required bool on,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> assignEqToOutput({
    required String commandId,
    required String outputId,
    required String profile,
  }) async {
    return unsupported;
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
  Future<Reply> like({
    required String commandId,
    required String trackId,
  }) async {
    return unsupported;
  }

  @override
  Future<Reply> unlike({
    required String commandId,
    required String trackId,
  }) async {
    return unsupported;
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
    return unsupported;
  }

  @override
  Future<Reply> unblock({
    required String commandId,
    required String blockId,
  }) async {
    return unsupported;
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
    return unsupported;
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
    return unsupported;
  }

  @override
  Future<Reply> setMixRatio({
    required String commandId,
    required int familiarPercent,
  }) async {
    return unsupported;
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
    return unsupported;
  }

  @override
  Future<Reply> dismiss({
    required String commandId,
    required String noticeId,
  }) async {
    return unsupported;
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
    return unsupported;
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
    return unsupported;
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
    return unsupported;
  }

  @override
  Future<Reply> checkForUpdate({required String commandId}) async {
    return unsupported;
  }

  @override
  Future<Reply> openUpdate({required String commandId}) async {
    return unsupported;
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
    return unsupported;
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
    return unsupported;
  }

  @override
  Future<Reply> exportDiagnostics({required String commandId}) async {
    return unsupported;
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
    return unsupported;
  }

  @override
  Future<Reply> removeUiPref({
    required String commandId,
    required String key,
  }) async {
    return unsupported;
  }
}
