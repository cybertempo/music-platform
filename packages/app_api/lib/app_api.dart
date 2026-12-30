import 'dart:async';

abstract interface class Read<T> {
  T get current;
  Stream<T> get changes;
}

enum ErrorCode {
  network,
  offline,
  rate_limited,
  not_found,
  unavailable,
  source_down,
  blocked_by_provider,
  extractor_outdated,
  forbidden,
  storage_full,
  cancelled,
  unsupported,
  stale_revision,
  invalid,
  internal,
  needs_sign_in,
  server_unreachable,
  permission_needed,
  cycle_rejected,
  needs_wifi,
}

sealed class Reply {
  const Reply();
}

final class Ack extends Reply {
  final String? createdId;
  const Ack({this.createdId});
}

final class Rejected extends Reply {
  final ErrorCode reason;
  final String message;
  final int? retryAfter;
  const Rejected(this.reason, [this.message = '', this.retryAfter]);
}

enum Status { idle, loading, buffering, playing, paused, ended, error }

enum Availability { available, offlineOnly, unavailable }

enum OfflineState { ready, partial, queued, failed }

enum Origin { manual, radio, linked, fallback }

enum RepeatMode { off, one, all, count }

enum EndBehaviour { stop, continueRadio, playFallbackPlaylist }

enum Connection { online, offline, limited }

enum ExtraKind {
  artwork,
  lyrics,
  metadataAndCredits,
  analysisAndWaveform,
  offlineRadio,
  artistAndAlbum,
}

enum ExtraState { ready, missing, off }

enum LinkKind { song, playlist, both }

enum PassageKind { pulseRegion, favourite }

enum FavouriteTag { melody, voice, rhythm, feeling }

enum PulseMode { off, periodic, intelligent }

enum Cue { manualRegion, detectedSection, steady }

enum SecondLine { none, romanized, translation }

abstract interface class ArtworkHandle {}

/// A song the app never picks by itself.
typedef BannedSong = ({TrackView track, String blockId, int bannedAt});

typedef TrackView = ({
  String trackId,
  String title,
  String? romanizedTitle,
  List<ArtistRef> artists,
  AlbumRef album,
  ArtworkHandle? artwork,
  int durationMs,
  String sourceLabel,
  String versionLabel,
  Availability availability,
  String? reason,
  OfflineState? offlineState,
  bool liked,
  bool inListenLater,
});
typedef Playback = ({
  Status status,
  String? entryId,
  TrackView? track,
  int positionMs,
  int sampledAt,
  int durationMs,
  int volume,
  String outputRouteName,
  ErrorCode? errorCode,
});
typedef Entry = ({
  String entryId,
  TrackView track,
  Origin origin,
  bool pinned,
  Reason? recommendationReason,
});
typedef Repeat = ({RepeatMode mode, int? count});

/// What happens once a queue entry has played. Nothing is taken out of the queue.
enum QueuePointKind {
  /// The music stops. Play goes on with the next entry.
  stopAfter,

  /// The queue starts again from its first entry, until the point is cleared.
  loopTo,

  /// Like `stopAfter`, for the last song of a group, whichever that is by then.
  stopAfterGroup,

  /// Once the queue gets to the group, that plays over and over until the point is
  /// cleared, the group ends or a song after it is played.
  loopGroup,
}

/// For a group, `entryId` is its last song. To set one, any of its songs will do.

typedef QueuePoint = ({String entryId, QueuePointKind kind});

/// A playlist that plays after the queue's own songs. Its songs join `entries` when
/// their turn comes, and the link then goes away.
typedef LinkedPlaylist = ({
  String linkId,
  String playlistId,
  String title,
  ArtworkHandle? artwork,
  int? trackCount,
});

/// Songs that stay together in the queue: always one unbroken run of at least two, in
/// queue order. A song added or dropped between two of them belongs to it too.
typedef QueueGroup = ({String groupId, String? name, List<String> entryIds});
typedef QueueView = ({
  int revision,
  List<Entry> entries,
  int currentIndex,
  Repeat repeat,
  Shuffle shuffle,
  EndBehaviour endBehaviour,
  String? playlistId,
  bool temporary,
  QueuePoint? point,
  List<LinkedPlaylist> linkedPlaylists,
  List<QueueGroup> groups,
});

enum SourceDownReason {
  offline,
  rate_limited,
  blocked_by_provider,
  extractor_outdated,
  server_unreachable,
}

/// retryAfter is the next engine retry deadline in UTC epoch milliseconds.
/// Clients display it without scheduling retries.
typedef SourceStatus = ({
  SourceDownReason? reason,
  int? retryAfter,
  bool savedPlayable,
  bool localPlayable,
  bool navidromePlayable,
  String source,
  bool browsingUp,
  bool audioUp,
  String message,
});
typedef SearchView = ({
  String query,
  SearchKind kind,
  List<SearchGroup> groups,
  List<MediaItem> items,
  List<SourceStatus> sources,
  bool loading,
  bool hasMore,
});
typedef Playlist = ({
  String playlistId,
  int revision,
  String title,
  String description,
  ArtworkHandle? artwork,
  String owner,
  List<({String entryId, TrackView track})> entries,
  int totalDuration,
  OfflineState? offlineState,
  bool smart,
  String? folderId,

  /// Songs that stay together, as in the queue. Playing or queueing the playlist makes
  /// the same groups there.
  List<QueueGroup> groups,

  /// The listener made it here, so its songs and name can be changed. An online
  /// playlist kept in the library can't be; `duplicatePlaylist` makes one that can.
  bool editable,
});
typedef Library = ({
  List<Playlist> playlists,
  List<Folder> folders,
  List<TrackView> listenLater,
  List<Tag> tags,
  List<TrackView> likedSongs,
  List<TrackView> localFiles,
  List<String> serverLibraries,
});
typedef PinReasons = ({bool manual, List<String> playlistIds, bool automatic});
typedef DownloadItem = ({
  TrackView track,
  OfflineState state,
  String? reason,
  PinReasons pinReasons,
});
const offlineLibraryId = 'offline:library';
typedef Tile = ({
  String playlistId,
  String title,
  int ready,
  int total,
  List<DownloadItem> items,
});
typedef Downloads = ({List<Tile> tiles, int storageUsed, int storageLimit});
typedef Extra = ({
  ExtraKind kind,
  ExtraState state,
  String? reason,
  int storageUsed,
});
typedef ImportRow = ({
  String rowId,
  TrackView track,
  String? reason,
  bool duplicate,
  TrackView? proposedMatch,
  double? confidence,
  List<TrackView> alternatives,
});
typedef ImportPreview = ({
  String previewId,
  LinkKind linkType,
  String source,
  String title,
  ArtworkHandle? artwork,
  String? owner,
  int itemCount,
  List<ImportRow> rows,
  String suggestedLocalName,
});
typedef Passage = ({
  String passageId,
  int startMs,
  int endMs,
  PassageKind kind,
  Set<FavouriteTag> tags,
  String timeBase,
});
typedef Pulse = ({
  PulseMode mode,
  int cycleS,
  double depthDb,
  Cue activeCueSource,
});
typedef Eq = ({
  bool enabled,
  String activeProfile,
  List<String> presetNames,
  List<double> bandGains,
  double preampDb,
  bool autoHeadroom,
  bool bypass,

  /// The selected output's own profile; empty when it uses the shared curve.
  String perOutputProfile,

  /// How far everything is turned down while the equalizer plays: the preamp, or
  /// more when auto headroom needs it.
  double appliedPreampDb,

  /// Auto headroom is off and the preamp isn't low enough: loud songs can distort.
  bool mayDistort,

  /// The Custom curve has changes that `saveCustomEq` would keep.
  bool unsaved,

  /// What the ten bands do together, from 20 Hz to 20 kHz, evenly spaced on a
  /// logarithmic axis. Without the preamp.
  List<({double hz, double db})> response,
});
typedef Session = ({
  bool privateMode,
  List<String> outsideRequests,
  int familiarPercent,
  int? sleepTimerRemaining,
  SleepTimer sleepTimer,
});
typedef Connectivity = ({Connection state, int lastChange});
typedef LyricLine = ({int startMs, String text, String? secondLine});
typedef Lyrics = ({
  String? plain,
  List<LyricLine> lines,
  String sourceLabel,
  int offsetMs,
});

enum Shuffle { off, tracks, albums }

enum Quality { best, dataSaver }

enum TimerMode { off, minutes, endOfTrack, afterTracks }

typedef SleepTimer = ({TimerMode mode, int? value, bool fadeOut});
typedef Reason = ({
  String code,
  String text,
  String source,
  String algorithmVersion,
});
typedef Folder = ({
  String id,
  String name,
  String? parent,
  List<String> children,
});
typedef Tag = ({String id, String name, int count});
typedef Shelf = ({
  String shelfId,
  String kind,
  String title,
  List<MediaItem> items,
  bool loading,
  ErrorCode? error,
});
typedef Artist = ({
  String name,
  String? romanizedName,
  ArtworkHandle? artwork,
  List<TrackView> topTracks,
  List<MediaItem> albums,
  List<TrackView> singles,
  List<MediaItem> appearsOn,
  List<MediaItem> relatedArtists,
  bool blocked,
});
typedef Album = ({
  String title,
  List<String> artists,
  int year,
  int? filmYear,
  ArtworkHandle? artwork,
  List<TrackView> tracks,
  int totalDuration,
  OfflineState? offlineState,
});
typedef Details = ({
  String title,
  String? romanizedTitle,
  List<String> artists,
  List<String> singers,
  List<String> composers,
  List<String> lyricists,
  String album,
  int? year,
  String? language,
  String? genre,
  List<String> credits,
  List<TrackView> versions,
  List<String> sources,
  String chosenVersion,
  ({int startMs, int endMs})? trim,
  String? identityCorrection,
  int playCount,
  int? providerPopularity,
  OfflineState? offlineState,
});
typedef HistoryEvent = ({
  String eventId,
  TrackView track,
  int playedAt,
  int playedMs,
  bool manual,
  String device,
});
typedef LocalFolder = ({
  String folderId,
  String displayLabel,
  int trackCount,
  int? lastScan,
  bool scanning,
  double progress,
  List<String> errors,
});
typedef Output = ({String id, String name, String kind, String eqProfile});

/// Noise cancelling changes how earbuds sound, so each mode has its own tuning. The
/// app can't tell which mode is on; the listener picks it.
enum TuningMode { normal, noiseCancelling, transparency }

/// What to listen for in a round of the listening test.
enum TuningFocus { bass, voices, treble, warmth, finalCheck }

enum TuningSide { a, b }

enum TuningAnswer { a, b, same }

enum HeadphoneForm { inEar, earbud, overEar }

/// `estimate`: made from the listening test on a device nobody measured, so never call
/// it a match. `mine`: aims for the listener's own sound. `target` null and not `mine`:
/// neutral. `beforeDb` and `afterDb`: how
/// far the device is from the target without and with the tuning, on paper.
typedef SavedTuning = ({
  bool estimate,
  String? device,
  String? target,
  bool mine,
  List<String> sources,
  double? beforeDb,
  double? afterDb,
  bool bassLimited,
});

/// `round` counts from 0. `rounds` is the most there can be; the test often ends
/// sooner. `side` is what is playing.
typedef TuningTest = ({
  int round,
  int rounds,
  TuningFocus focus,
  TuningSide side,
});

/// The tuning of the selected output. `comparing`: the original is playing at matched
/// loudness. `lastTestApplied`: false when the original sound won the listening test.
/// `hasTaste`: the listener's own sound is known and can go on any measured device.
/// `speaker`: they said this output is a speaker, not headphones.
typedef Tuning = ({
  TuningMode mode,
  bool enabled,
  bool comparing,
  SavedTuning? current,
  List<TuningMode> savedModes,
  TuningTest? test,
  bool? lastTestApplied,
  bool hasTaste,
  bool speaker,
});

/// Why a hearing check gave no result. `tooLoud` and `tooQuiet`: change the phone's
/// volume and start again. `guessing`: beeps were "heard" that never played.
enum HearingProblem { tooLoud, tooQuiet, guessing }

/// The hearing check. Not a medical test. `step` is null when none is running;
/// `rightEar` is the ear being tested. One step takes several beeps: `beep` is which one
/// is asked about, from 1 (0 when none is), and `progress` (0 to 1) covers the whole check
/// and grows with every answer. It starts with `settingVolume`: the listener changes the
/// phone's own volume, not the app's, until the test beep is soft but clear.
/// `answerHearingCheck(heard: true)` then means "it's right", `false` plays it again.
/// `volumeChanged`: it is back there because the volume changed during the check.
/// `phoneVolume` is that volume, 0 to 1, or null if unknown. `playing`: its sound is playing now. `helps`: how the last one ended: whether the
/// ears differ enough to change the sound. `largeDifference`: suggest checking the
/// fit, repeating it, and an audiologist if it stays.
typedef HearingCheck = ({
  bool saved,
  bool enabled,
  int? step,
  int steps,
  int beep,
  double progress,
  bool playing,
  bool settingVolume,
  bool volumeChanged,
  double? phoneVolume,
  bool rightEar,
  bool? helps,
  bool largeDifference,
  HearingProblem? problem,
});

enum LoudnessWarning { tooLoud, weekUsedUp }

/// How loud the listening is, as an estimate: never call a level safe. `levelDb` null:
/// nothing plays into the listener's ears. `weekShare`: the part of a week's safe
/// listening used in the last seven days, over 1 when it is used up. `warning` stays
/// until dismissed.
typedef Loudness = ({
  bool on,
  double limitDb,
  double? levelDb,
  double weekShare,
  LoudnessWarning? warning,
});
typedef Headphone = ({String name, HeadphoneForm form, String source});

/// Null numbers: the device isn't measured, so how close it gets isn't known.
typedef HeadphoneSuggestion = ({
  String name,
  double? beforeDb,
  double? afterDb,
  bool bassLimited,
});

/// What the listener can pick from. `guesses`: what the selected output probably is.
typedef TuningChoices = ({
  String query,
  List<Headphone> results,
  List<Headphone> guesses,
  List<HeadphoneSuggestion> suggestions,
  bool loading,
});

/// Where the first-launch setup stands. `needed`: never answered, so offer it.
/// `unavailable`: this build doesn't have it, so show nothing.
enum TasteStatus { needed, skipped, done, unavailable }

typedef TasteLanguage = ({
  String code,
  String name,
  String nativeName,
  bool picked,
});
typedef TasteArtist = ({
  String artistId,
  String name,
  ArtworkHandle? artwork,
  bool picked,
});

/// What the listener said they like. Every tap is saved at once. `artists`: the grid to
/// show: matches for `query`, or suggestions when it is empty; similar artists appear
/// right after one that is picked. `error`: why the grid couldn't load.
typedef Taste = ({
  TasteStatus status,
  List<TasteLanguage> languages,
  String query,
  List<TasteArtist> artists,
  List<TasteArtist> pickedArtists,
  bool loading,
  ErrorCode? error,
});

/// `unavailable`: this build doesn't have moment mode, so show nothing. `starting`: looking
/// for songs; the music so far goes on.
enum MomentStatus { off, starting, on, unavailable }

/// Moment mode: music for what the listener wants right now, kept apart from their
/// general taste. `text`: the description it goes by; null while it goes by `picks`, the
/// songs the listener chose (empty: the next song they play is the first). `understood`:
/// labels for what the app read in `text`. `loose`: the songs are only close to it.
/// `examples`: descriptions to offer. `preview`: labels for the text being typed.
/// `error`: why the last start failed.
typedef Moment = ({
  MomentStatus status,
  String? text,
  List<String> understood,
  bool loose,
  List<TrackView> picks,
  List<String> examples,
  List<String> preview,
  ErrorCode? error,
});

enum DataSaverMode { off, mobileData, always }

/// Data saver: smaller audio and covers, off unless the listener turns it on. Saved songs
/// are always the best quality. `available`: false means this build doesn't have it, so
/// show nothing. `active`: data is being saved right now. `knowsConnection`: the device
/// can tell mobile data from Wi-Fi; when false, don't offer `mobileData`.
typedef DataSaver = ({
  bool available,
  DataSaverMode mode,
  bool active,
  bool knowsConnection,
});
typedef LinkRule = ({String ruleId, TrackView trackA, TrackView trackB});
typedef Notice = ({
  String noticeId,
  String kind,
  String textCode,
  List<String> relatedIds,
  int expiresAt,
});
typedef DownloadSettings = ({
  Quality quality,
  bool wifiOnly,
  int storageLimit,
  Map<ExtraKind, bool> extras,
});
typedef Settings = ({
  String scriptDisplay,
  String translationLanguage,
  bool crashReports,
  String scrobblingSummary,
  bool discordStatus,
  String startupBehaviour,
  String language,
});
typedef Feature = ({
  String id,
  String name,
  bool on,
  String milestone,
  String description,
});
typedef Plugin = ({
  String moduleId,
  String name,
  String kind,
  String version,
  List<String> capabilities,
  bool on,
});

sealed class Rule {
  const Rule();
}

class RuleGroup extends Rule {
  final String op;
  final bool not;
  final List<Rule> items;
  const RuleGroup(this.op, this.not, this.items);
}

class Condition extends Rule {
  final String field, comparator;
  final Object? value;
  const Condition(this.field, this.comparator, this.value);
}

typedef SmartOptions = ({
  String sort,
  int? count,
  int? targetintMs,
  int? maxPerArtist,
  int? maxPerSinger,
  String refresh,
  bool pinOffline,
});
typedef Schedule = ({
  String id,
  String name,
  List<({String kind, int durationS, int? targetSpm, String? energy})> steps,
  int repeat,
});
typedef Server = ({
  String serverId,
  String kind,
  String displayName,
  String addressLabel,
  bool signedIn,
  String reachability,
  int? lastCheck,
  bool writableShare,
});
typedef ImportJob = ({
  String importId,
  String source,
  String fileLabel,
  String state,
  String? reason,
  double progress,
  int rows,
  int matched,
  int unresolved,
  int duplicates,
  bool undoable,
});
typedef Device = ({
  String deviceId,
  String name,
  String platform,
  bool online,
  int? lastSeen,
  TrackView? playing,
});
typedef Helper = ({
  String version,
  bool updateAvailable,
  String state,
  String? reason,
});

/// A later milestone has a stream but no data until it is supported.
sealed class AvailabilityResult<T> {
  const AvailabilityResult();
}

final class Unsupported<T> extends AvailabilityResult<T> {
  const Unsupported();
}

final class Supported<T> extends AvailabilityResult<T> {
  final T value;
  const Supported(this.value);
}

/// When supported, missing is true until the 1,000 normalized peaks exist.
typedef Waveform = ({int durationMs, List<double> peaks, bool missing});
typedef WaveformDetail = ({
  String trackId,
  int startMs,
  int endMs,
  List<double> peaks,
});

abstract interface class AppApi {
  Read<AvailabilityResult<Waveform>> waveform(String trackId);
  Read<AvailabilityResult<WaveformDetail>> get waveformDetail;
  Read<({List<Output> available, String selected})> get outputs;
  Read<
    ({
      double? crossfadeSeconds,
      bool gapless,
      bool normalisation,
      bool holdToPreview,
      Map<String, String?> effects,
    })
  >
  get playbackModes;
  Read<List<LinkRule>> get linkedTracks;
  Read<List<Notice>> get notices;
  Read<List<Shelf>> get home;
  Read<Taste> get taste;
  Read<Moment> get moment;
  Read<List<Shelf>> get explore;
  Read<List<String>> get recentSearches;
  Read<Artist?> artist(String artistId);
  Read<Album?> album(String albumId);
  Read<Playlist?> playlist(String playlistId);
  Read<Details?> trackDetails(String trackId);
  Read<({List<HistoryEvent> items, bool hasMore})> get history;
  Read<List<LocalFolder>> get localFolders;
  Read<DownloadSettings> get downloadSettings;
  Read<DataSaver> get dataSaver;
  Read<({Map<String, int> totals, Map<String, List<String>> reasons})>
  get storage;
  Read<Settings> get settings;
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
  get appUpdate;
  Read<Map<String, Helper>> get helpers;
  Read<({bool batteryOptimisation, bool notifications, bool localFiles})?>
  get deviceHealth;
  Read<List<Feature>> get features;
  Read<List<Plugin>> get plugins;
  Read<Map<String, Object>> get uiPrefs;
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
  smartPlaylist(String playlistId);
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
  get smartPreview;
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
  stats(String period);
  Read<AvailabilityResult<List<Server>>> get servers;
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
  get serverJobs;
  Read<AvailabilityResult<List<ImportJob>>> get historyImports;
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
  importReview(String importId);
  Read<AvailabilityResult<List<Passage>>> passages(String trackId);
  Read<AvailabilityResult<Pulse>> get pulse;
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
  get lift;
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
  get cadence;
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
  get intervals;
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
  get autoEqResults;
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
  get recommendation;
  Read<
    AvailabilityResult<List<({String blockId, String target, int createdAt})>>
  >
  get blocks;

  /// The songs the listener banned, newest first, with what a list shows of them.
  /// `unblock(blockId)` takes a song off it.
  Read<List<BannedSong>> get bannedSongs;
  Read<
    AvailabilityResult<
      List<
        ({String feedbackId, String kind, String target, String aspect, int at})
      >
    >
  >
  get feedbackLog;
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
  get devices;
  Read<
    AvailabilityResult<
      ({String state, String? code, int? expiresAt, String? reason})
    >
  >
  get pairing;
  Read<
    AvailabilityResult<
      ({String handoffId, String target, String state, String? reason})
    >
  >
  get handoff;
  Read<AvailabilityResult<String>> get remoteTarget;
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
  get sync;
  Read<
    AvailabilityResult<Map<String, ({bool connected, bool on, int pending})>>
  >
  get scrobbling;
  Read<
    AvailabilityResult<
      ({int? lastExport, String? label, String restoreState, String? reason})
    >
  >
  get backups;
  Read<AvailabilityResult<List<({bool pass, String detail})>>> get diagnostics;

  Read<Playback> get playback;
  Read<QueueView> get queue;
  Read<SearchView> get search;
  Read<Library> get library;

  /// Track IDs the listener disliked, for the menus' Dislike state.
  Read<Set<String>> get dislikedTracks;
  Read<Downloads> get downloads;
  Read<List<Extra>> offlineExtras(String trackId);
  Read<ImportPreview?> get importPreview;
  Read<Eq> get eq;
  Read<Tuning> get tuning;
  Read<TuningChoices> get tuningChoices;
  Read<HearingCheck> get hearing;

  /// A call, an alarm, another app or unplugged headphones stopped the running listening
  /// test or hearing check. It keeps its place and goes on only when the listener says so:
  /// `resume` for the listening test, `replayHearingBeep` for the hearing check. Until then
  /// answers are rejected. Going on is rejected with `unavailable` during a call.
  Read<bool> get testInterrupted;
  Read<Loudness> get loudness;
  Read<List<SourceStatus>> get sources;
  Read<Session> get session;
  Read<Connectivity> get connectivity;
  Read<Lyrics> lyrics(String trackId);
  Commands get commands;
}

typedef ArtistRef = ({String artistId, String name, String? romanizedName});
typedef AlbumRef = ({String? albumId, String title});

enum SearchKind { all, songs, videos, albums, artists, playlists }

enum VersionKind { original, live, cover, remix, video }

enum MediaKind { track, album, playlist, artist }

typedef MediaItem = ({
  MediaKind kind,
  String id,
  String title,
  String? romanizedTitle,
  String subtitle,
  ArtworkHandle? artwork,
  TrackView? track,
});
typedef SearchGroup = ({
  String recordingId,
  TrackView primary,
  List<({VersionKind kind, TrackView track})> versions,
});

sealed class LoadTarget {
  String get kind;
  String? get id;
  const LoadTarget();
  static const search = _Page('search');
  static const history = _Page('history');
  static LoadTarget playlist(String id) => _Page('playlist', id);
  static LoadTarget homeShelf(String id) => _Page('homeShelf', id);
  static LoadTarget exploreShelf(String id) => _Page('exploreShelf', id);
}

final class _Page extends LoadTarget {
  final String kind;
  final String? id;
  const _Page(this.kind, [this.id]);
}

abstract interface class Commands {
  Future<Reply> loadWaveformDetail({
    required String commandId,
    required String trackId,
    required int startMs,
    required int endMs,
    required int points,
  });
  Future<Reply> play({
    required String commandId,
    String? trackId,
    String? entryId,
  });
  Future<Reply> playCollection({
    required String commandId,
    required String kind,
    required String id,
    required int startIndex,
    required bool shuffle,
  });
  Future<Reply> pause({required String commandId});
  Future<Reply> resume({required String commandId});
  Future<Reply> seek({required String commandId, required int ms});
  Future<Reply> seekBy({required String commandId, required int ms});
  Future<Reply> next({required String commandId});
  Future<Reply> previous({required String commandId});
  Future<Reply> setVolume({required String commandId, required int volume});
  Future<Reply> selectOutput({
    required String commandId,
    required String outputId,
  });
  Future<Reply> playTemporarily({
    required String commandId,
    required List<String> trackIds,
  });
  Future<Reply> playNext({
    required String commandId,
    required int expectedRevision,
    required String trackId,
  });
  Future<Reply> addToQueue({
    required String commandId,
    required int expectedRevision,
    required List<String> trackIds,
  });

  /// Adds songs right after an entry.
  Future<Reply> insertAfter({
    required String commandId,
    required int expectedRevision,
    required String entryId,
    required List<String> trackIds,
  });

  /// Adds a whole `album` or `playlist` right after an entry, or without one after the
  /// songs the listener queued. No revision: loading the songs can take a moment, and
  /// the entry says where they go.
  Future<Reply> addCollectionToQueue({
    required String commandId,
    required String kind,
    required String id,
    String? afterEntryId,
  });

  /// Stops or loops the queue at an entry; null plays on as usual.
  Future<Reply> setQueuePoint({
    required String commandId,
    required int expectedRevision,
    required QueuePoint? point,
  });

  /// Plays a playlist after the queue and the playlists linked before it.
  Future<Reply> linkPlaylist({
    required String commandId,
    required String playlistId,
  });
  Future<Reply> unlinkPlaylist({
    required String commandId,
    required int expectedRevision,
    required String linkId,
  });
  Future<Reply> moveLinkedPlaylist({
    required String commandId,
    required int expectedRevision,
    required String linkId,
    required int toIndex,
  });
  Future<Reply> remove({
    required String commandId,
    required int expectedRevision,
    required String entryId,
  });
  Future<Reply> move({
    required String commandId,
    required int expectedRevision,
    required String entryId,
    required int toIndex,
  });

  /// Moves entries next to each other, in the order given. The first ends up at
  /// `toIndex`, counted without them. Dropped inside a group they join it; moved away
  /// from their group they leave it.
  Future<Reply> moveEntries({
    required String commandId,
    required int expectedRevision,
    required List<String> entryIds,
    required int toIndex,
  });

  /// If the current entry is among them, the next one that stays plays.
  Future<Reply> removeEntries({
    required String commandId,
    required int expectedRevision,
    required List<String> entryIds,
  });

  /// Takes back the last `move`, `moveEntries`, `remove`, `removeEntries`,
  /// `shuffleEntries`, `groupEntries` or `ungroup`, once. What plays goes on playing. Rejected with
  /// `not_found` when there is none, also after shuffling or clearing the queue.
  Future<Reply> undoQueueEdit({
    required String commandId,
    required int expectedRevision,
  });

  /// Groups two or more entries, in the order given, where the first of them that is
  /// still to come is. The current entry leads if it is one of them. `Ack.createdId` is
  /// the group. `point`: also stop after it or loop it.
  Future<Reply> groupEntries({
    required String commandId,
    required int expectedRevision,
    required List<String> entryIds,
    QueuePointKind? point,
  });

  /// Up to 40 characters; an empty name takes it away.
  Future<Reply> renameGroup({
    required String commandId,
    required int expectedRevision,
    required String groupId,
    required String name,
  });

  /// Mixes those of these songs that are still to come, gathered where the first of them
  /// is. The rest of the queue keeps its order. `undoQueueEdit` takes it back.
  Future<Reply> shuffleEntries({
    required String commandId,
    required int expectedRevision,
    required List<String> entryIds,
  });

  /// Ends a group, or takes only `entryIds` out of it. Each song goes back beside the
  /// songs it was between, if one of them is still to come; otherwise it stays here.
  Future<Reply> ungroup({
    required String commandId,
    required int expectedRevision,
    required String groupId,
    List<String>? entryIds,
  });
  Future<Reply> pinEntry({
    required String commandId,
    required String entryId,
    required bool on,
    required int expectedRevision,
  });
  Future<Reply> setRepeat({
    required String commandId,
    required int expectedRevision,
    required Repeat repeat,
  });
  Future<Reply> setShuffle({
    required String commandId,
    required int expectedRevision,
    required Shuffle mode,
  });
  Future<Reply> setEndBehaviour({
    required String commandId,
    required int expectedRevision,
    required EndBehaviour behaviour,
    String? playlistId,
  });
  Future<Reply> clearAutoplay({
    required String commandId,
    required int expectedRevision,
  });
  Future<Reply> clearQueue({
    required String commandId,
    required int expectedRevision,
  });
  Future<Reply> linkTracks({
    required String commandId,
    required String trackA,
    required String trackB,
    required int expectedRevision,
  });
  Future<Reply> unlinkTracks({
    required String commandId,
    required String ruleId,
    required int expectedRevision,
  });
  Future<Reply> setCrossfade({
    required String commandId,
    required double seconds,
  });
  Future<Reply> setGapless({required String commandId, required bool on});
  Future<Reply> setNormalisation({required String commandId, required bool on});
  Future<Reply> startHoldPreview({
    required String commandId,
    required String trackId,
  });
  Future<Reply> endHoldPreview({required String commandId});
  Future<Reply> search({
    required String commandId,
    required String query,
    SearchKind kind = SearchKind.all,
  });
  Future<Reply> loadMore({
    required String commandId,
    required LoadTarget target,
  });
  Future<Reply> openLink({required String commandId, required String text});
  Future<Reply> clearRecentSearches({required String commandId});
  Future<Reply> removeRecentSearch({
    required String commandId,
    required String query,
  });
  Future<Reply> loadHome({required String commandId});
  Future<Reply> refreshHome({required String commandId});

  /// Replaces the picked languages, by `code`.
  Future<Reply> setTasteLanguages({
    required String commandId,
    required List<String> codes,
  });

  /// Fills `taste.artists` with popular artists in the picked languages.
  Future<Reply> loadTasteArtists({required String commandId});

  /// Empty: back to the suggestions.
  Future<Reply> searchTasteArtists({
    required String commandId,
    required String query,
  });
  Future<Reply> setTasteArtist({
    required String commandId,
    required String artistId,
    required bool on,
  });

  /// Saves the setup and reloads home; answers when the new rows are there.
  Future<Reply> finishTasteSetup({required String commandId});
  Future<Reply> skipTasteSetup({required String commandId});

  /// Turns moment mode on for a short description, or switches to it, and plays. When it
  /// is rejected, the music and the mode stay as they were.
  Future<Reply> startMoment({required String commandId, required String text});

  /// Turns moment mode on for picked songs and plays them, then the most similar ones.
  /// With none, the music goes on and the next song played is the first pick.
  Future<Reply> startMomentFromSongs({
    required String commandId,
    required List<String> trackIds,
  });

  /// Turns it off: the song finishes, then the queue from before comes back.
  Future<Reply> stopMoment({required String commandId});

  /// Updates `moment.preview` for the text being typed.
  Future<Reply> previewMoment({
    required String commandId,
    required String text,
  });
  Future<Reply> loadExplore({
    required String commandId,
    required String section,
  });
  Future<Reply> openArtist({
    required String commandId,
    required String artistId,
  });
  Future<Reply> openAlbum({required String commandId, required String albumId});
  Future<Reply> openPlaylist({
    required String commandId,
    required String playlistId,
  });
  Future<Reply> openTrackDetails({
    required String commandId,
    required String trackId,
  });
  Future<Reply> chooseVersion({
    required String commandId,
    required String trackId,
    required String versionTrackId,
  });
  Future<Reply> correctIdentity({
    required String commandId,
    required String trackId,
    required String recordingId,
  });
  Future<Reply> setTrim({
    required String commandId,
    required String trackId,
    int? startMs,
    int? endMs,
  });
  Future<Reply> clearTrim({required String commandId, required String trackId});
  Future<Reply> shareLink({required String commandId, required String trackId});

  /// `Ack.createdId` is the playlist. With `trackIds` it has those songs from the start;
  /// if one can't be found, nothing is made.
  Future<Reply> createPlaylist({
    required String commandId,
    required String name,
    String? folderId,
    List<String> trackIds = const [],
  });
  Future<Reply> renamePlaylist({
    required String commandId,
    required String id,
    required String name,
    required int expectedRevision,
  });
  Future<Reply> setPlaylistDescription({
    required String commandId,
    required String id,
    required String text,
    required int expectedRevision,
  });
  Future<Reply> deletePlaylist({
    required String commandId,
    required String id,
    required int expectedRevision,
  });
  Future<Reply> addToPlaylist({
    required String commandId,
    required String id,
    required List<String> trackIds,
    required int expectedRevision,
  });
  Future<Reply> removeFromPlaylist({
    required String commandId,
    required String id,
    required List<String> entryIds,
    required int expectedRevision,
  });
  Future<Reply> movePlaylistEntry({
    required String commandId,
    required String id,
    required String entryId,
    required int toIndex,
    required int expectedRevision,
  });

  /// Like `moveEntries`, in a playlist. The commands below are like those of the queue
  /// too. Each is only for playlists that are `editable`.
  Future<Reply> movePlaylistEntries({
    required String commandId,
    required String id,
    required List<String> entryIds,
    required int toIndex,
    required int expectedRevision,
  });
  Future<Reply> shufflePlaylistEntries({
    required String commandId,
    required String id,
    required List<String> entryIds,
    required int expectedRevision,
  });

  /// `Ack.createdId` is the group.
  Future<Reply> groupPlaylistEntries({
    required String commandId,
    required String id,
    required List<String> entryIds,
    required int expectedRevision,
  });
  Future<Reply> ungroupPlaylistEntries({
    required String commandId,
    required String id,
    required String groupId,
    List<String>? entryIds,
    required int expectedRevision,
  });
  Future<Reply> renamePlaylistGroup({
    required String commandId,
    required String id,
    required String groupId,
    required String name,
    required int expectedRevision,
  });

  /// Takes back the last move, removal, shuffle, grouping or ungrouping in this playlist,
  /// once, until the app closes or another playlist is edited. Songs added since stay.
  Future<Reply> undoPlaylistEdit({
    required String commandId,
    required String id,
    required int expectedRevision,
  });
  Future<Reply> duplicatePlaylist({
    required String commandId,
    required String id,
    required int expectedRevision,
  });

  /// Keeps an online playlist in the library. `savePlaylist` downloads instead.
  Future<Reply> addPlaylistToLibrary({
    required String commandId,
    required String playlistId,
  });
  Future<Reply> removePlaylistFromLibrary({
    required String commandId,
    required String playlistId,
  });
  Future<Reply> createFolder({
    required String commandId,
    required String name,
    String? parentId,
  });
  Future<Reply> renameFolder({
    required String commandId,
    required String folderId,
    required String name,
  });
  Future<Reply> deleteFolder({
    required String commandId,
    required String folderId,
  });
  Future<Reply> moveToFolder({
    required String commandId,
    String? playlistId,
    String? folderId,
    String? parentId,
  });
  Future<Reply> createTag({required String commandId, required String name});
  Future<Reply> renameTag({
    required String commandId,
    required String tagId,
    required String name,
  });
  Future<Reply> deleteTag({required String commandId, required String tagId});
  Future<Reply> tag({
    required String commandId,
    required List<String> trackIds,
    required String tagId,
  });
  Future<Reply> untag({
    required String commandId,
    required List<String> trackIds,
    required String tagId,
  });
  Future<Reply> addToListenLater({
    required String commandId,
    required List<String> trackIds,
  });
  Future<Reply> removeFromListenLater({
    required String commandId,
    required List<String> trackIds,
  });
  Future<Reply> previewSmartPlaylist({
    required String commandId,
    required RuleGroup rules,
  });
  Future<Reply> createSmartPlaylist({
    required String commandId,
    required String name,
    required RuleGroup rules,
    required SmartOptions options,
  });
  Future<Reply> updateSmartPlaylist({
    required String commandId,
    required String id,
    required RuleGroup rules,
    required SmartOptions options,
    required int expectedRevision,
  });
  Future<Reply> refreshSmartPlaylist({
    required String commandId,
    required String id,
    required int expectedRevision,
  });
  Future<Reply> save({required String commandId, required String trackId});
  Future<Reply> unsave({required String commandId, required String trackId});
  Future<Reply> cancelSave({
    required String commandId,
    required String trackId,
  });
  Future<Reply> savePlaylist({
    required String commandId,
    required String playlistId,
  });
  Future<Reply> unsavePlaylist({
    required String commandId,
    required String playlistId,
  });
  Future<Reply> retryMissing({
    required String commandId,
    required String playlistId,
  });
  Future<Reply> setOfflineExtra({
    required String commandId,
    required ExtraKind kind,
    required bool on,
    required bool applyToExisting,
  });
  Future<Reply> setDownloadQuality({
    required String commandId,
    required Quality quality,
  });
  Future<Reply> setWifiOnly({required String commandId, required bool on});
  Future<Reply> setDataSaver({
    required String commandId,
    required DataSaverMode mode,
  });
  Future<Reply> setStorageLimit({
    required String commandId,
    required int bytes,
  });
  Future<Reply> clearTemporaryCache({required String commandId});
  Future<Reply> addLocalFolder({required String commandId});
  Future<Reply> removeLocalFolder({
    required String commandId,
    required String folderId,
  });
  Future<Reply> rescanLocalFolder({
    required String commandId,
    required String folderId,
  });
  Future<Reply> addServer({
    required String commandId,
    required String kind,
    required String address,
  });
  Future<Reply> signInServer({
    required String commandId,
    required String serverId,
    required String username,
    required String password,
  });
  Future<Reply> testServer({
    required String commandId,
    required String serverId,
  });
  Future<Reply> removeServer({
    required String commandId,
    required String serverId,
  });
  Future<Reply> saveToServer({
    required String commandId,
    required List<String> trackIds,
    required String serverId,
  });
  Future<Reply> retryServerJob({
    required String commandId,
    required String jobId,
  });
  Future<Reply> cancelServerJob({
    required String commandId,
    required String jobId,
  });
  Future<Reply> previewImport({
    required String commandId,
    required String link,
    LinkKind? kindHint,
  });
  Future<Reply> chooseImportMatch({
    required String commandId,
    required String previewId,
    required String rowId,
    String? trackId,
    required bool skip,
  });
  Future<Reply> addImportToLibrary({
    required String commandId,
    required String previewId,
    required String localName,
  });
  Future<Reply> refreshImport({
    required String commandId,
    required String playlistId,
  });
  Future<Reply> startHistoryImport({
    required String commandId,
    required String source,
  });
  Future<Reply> chooseHistoryMatch({
    required String commandId,
    required String importId,
    required String rowId,
    String? trackId,
    required bool skip,
  });
  Future<Reply> finishHistoryImport({
    required String commandId,
    required String importId,
  });
  Future<Reply> undoHistoryImport({
    required String commandId,
    required String importId,
  });
  Future<Reply> loadMoreHistory({required String commandId});
  Future<Reply> removeHistoryEvent({
    required String commandId,
    required String eventId,
  });
  Future<Reply> clearHistory({
    required String commandId,
    required String range,
  });
  Future<Reply> setHistorySync({required String commandId, required bool on});
  Future<Reply> savePassage({
    required String commandId,
    required String trackId,
    required int startMs,
    required int endMs,
    required PassageKind kind,
    required Set<FavouriteTag> tags,
  });
  Future<Reply> updatePassage({
    required String commandId,
    required String passageId,
    required int startMs,
    required int endMs,
  });
  Future<Reply> removePassage({
    required String commandId,
    required String passageId,
  });
  Future<Reply> previewPassage({
    required String commandId,
    required String trackId,
    required int startMs,
    required int endMs,
  });
  Future<Reply> setPulseMode({
    required String commandId,
    required PulseMode mode,
  });
  Future<Reply> setPulsePeriodic({
    required String commandId,
    required int cycleS,
    required double depthDb,
  });
  Future<Reply> allowFavouritesAsPulseCues({
    required String commandId,
    required bool on,
  });
  Future<Reply> setLift({required String commandId, required bool on});
  Future<Reply> setLiftLevels({
    required String commandId,
    required double baselineReductionDb,
    required double rampS,
  });
  Future<Reply> setCadence({
    required String commandId,
    required bool match,
    int? spm,
    required String source,
  });
  Future<Reply> setTempoMultiplier({
    required String commandId,
    required String multiplier,
  });
  Future<Reply> saveIntervalSchedule({
    required String commandId,
    required Schedule schedule,
  });
  Future<Reply> deleteIntervalSchedule({
    required String commandId,
    required String id,
  });
  Future<Reply> startIntervals({
    required String commandId,
    required String scheduleId,
  });
  Future<Reply> stopIntervals({required String commandId});
  Future<Reply> planWorkoutQueue({
    required String commandId,
    required String scheduleId,
  });
  Future<Reply> setEq({required String commandId, required bool enabled});
  Future<Reply> selectEqPreset({
    required String commandId,
    required String name,
  });
  Future<Reply> setEqBand({
    required String commandId,
    required int index,
    required double gainDb,
  });
  Future<Reply> saveCustomEq({required String commandId});
  Future<Reply> setPreamp({required String commandId, required double db});
  Future<Reply> setAutoHeadroom({required String commandId, required bool on});
  Future<Reply> setEqBypass({required String commandId, required bool on});
  Future<Reply> assignEqToOutput({
    required String commandId,
    required String outputId,
    required String profile,
  });
  Future<Reply> searchAutoEq({
    required String commandId,
    required String query,
  });
  Future<Reply> applyAutoEq({
    required String commandId,
    required String profileId,
  });
  Future<Reply> searchHeadphones({
    required String commandId,
    required String query,
  });
  Future<Reply> loadTuningSuggestions({
    required String commandId,
    String? device,
    HeadphoneForm form = HeadphoneForm.inEar,
  });
  Future<Reply> applyTuning({
    required String commandId,
    String? device,
    String? target,
    bool mine = false,
  });
  Future<Reply> setTuningEnabled({required String commandId, required bool on});
  Future<Reply> setTuningMode({
    required String commandId,
    required TuningMode mode,
  });
  Future<Reply> compareTuning({
    required String commandId,
    required bool original,
  });
  Future<Reply> removeTuning({required String commandId});
  Future<Reply> startTuningTest({required String commandId});
  Future<Reply> playTuningTestSide({
    required String commandId,
    required TuningSide side,
  });
  Future<Reply> answerTuningTest({
    required String commandId,
    required TuningAnswer answer,
  });
  Future<Reply> undoTuningTestAnswer({required String commandId});
  Future<Reply> cancelTuningTest({required String commandId});
  Future<Reply> setTuningSpeaker({
    required String commandId,
    required bool speaker,
  });
  Future<Reply> startHearingCheck({required String commandId});
  Future<Reply> replayHearingBeep({required String commandId});
  Future<Reply> answerHearingCheck({
    required String commandId,
    required bool heard,
  });
  Future<Reply> cancelHearingCheck({required String commandId});
  Future<Reply> setHearingHelp({required String commandId, required bool on});
  Future<Reply> removeHearingCheck({required String commandId});
  Future<Reply> setLoudnessWarnings({
    required String commandId,
    required bool on,
    required double limitDb,
  });
  Future<Reply> dismissLoudnessWarning({required String commandId});
  Future<Reply> like({required String commandId, required String trackId});
  Future<Reply> unlike({required String commandId, required String trackId});

  /// Less like this: the song and its artists are suggested less often. Takes back a like.
  Future<Reply> dislike({required String commandId, required String trackId});
  Future<Reply> undislike({required String commandId, required String trackId});
  Future<Reply> likeAspect({
    required String commandId,
    String? trackId,
    String? passageId,
    required FavouriteTag aspect,
  });
  Future<Reply> notNow({required String commandId, required String trackId});
  Future<Reply> blockArtist({
    required String commandId,
    required String artistId,
  });

  /// Ban: the app never picks the song, in any version, until `unblock`. Its artists are
  /// not affected, and the listener can still play it.
  Future<Reply> blockTrack({
    required String commandId,
    required String trackId,
  });
  Future<Reply> unblock({required String commandId, required String blockId});
  Future<Reply> undoFeedback({
    required String commandId,
    required String feedbackId,
  });
  Future<Reply> setRecommendationSource({
    required String commandId,
    required String sourceId,
    required bool on,
  });
  Future<Reply> pauseLearning({required String commandId, required bool on});
  Future<Reply> resetLearning({
    required String commandId,
    required String scope,
  });
  Future<Reply> setLyricsOffset({
    required String commandId,
    required String trackId,
    required int ms,
  });
  Future<Reply> setLyricsSecondLine({
    required String commandId,
    required SecondLine secondLine,
  });
  Future<Reply> setPrivateMode({required String commandId, required bool on});
  Future<Reply> setMixRatio({
    required String commandId,
    required int familiarPercent,
  });
  Future<Reply> setSleepTimer({
    required String commandId,
    required SleepTimer timer,
  });
  Future<Reply> undo({required String commandId, required String noticeId});
  Future<Reply> dismiss({required String commandId, required String noticeId});
  Future<Reply> connectScrobbler({
    required String commandId,
    required String service,
  });
  Future<Reply> disconnectScrobbler({
    required String commandId,
    required String service,
  });
  Future<Reply> setScrobbling({
    required String commandId,
    required String service,
    required bool on,
  });
  Future<Reply> startPairing({required String commandId});
  Future<Reply> confirmPairing({
    required String commandId,
    required String code,
  });
  Future<Reply> revokeDevice({
    required String commandId,
    required String deviceId,
  });
  Future<Reply> controlDevice({required String commandId, String? deviceId});
  Future<Reply> handoff({required String commandId, required String deviceId});
  Future<Reply> castTo({required String commandId, required String receiverId});
  Future<Reply> stopCasting({required String commandId});
  Future<Reply> setScriptDisplay({
    required String commandId,
    required String mode,
  });
  Future<Reply> setTranslationLanguage({
    required String commandId,
    required String code,
  });
  Future<Reply> setCrashReports({required String commandId, required bool on});
  Future<Reply> setAppLanguage({
    required String commandId,
    required String code,
  });
  Future<Reply> setFeature({
    required String commandId,
    required String id,
    required bool on,
  });
  Future<Reply> setPluginEnabled({
    required String commandId,
    required String moduleId,
    required bool on,
  });
  Future<Reply> setUpdateChannel({
    required String commandId,
    required String channel,
  });
  Future<Reply> checkForUpdate({required String commandId});
  Future<Reply> openUpdate({required String commandId});
  Future<Reply> updateHelpers({required String commandId});
  Future<Reply> openSystemSetting({
    required String commandId,
    required String setting,
  });
  Future<Reply> exportBackup({required String commandId});
  Future<Reply> restoreBackup({required String commandId});
  Future<Reply> runDiagnostics({required String commandId});
  Future<Reply> exportDiagnostics({required String commandId});
  Future<Reply> setWindowMode({
    required String commandId,
    required String mode,
  });
  Future<Reply> setUiPref({
    required String commandId,
    required String key,
    required Object value,
  });
  Future<Reply> removeUiPref({required String commandId, required String key});
}
