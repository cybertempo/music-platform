import 'dart:async';
import 'dart:convert';

import 'package:app_api/app_api.dart';

import '../platform/audio_focus.dart';
import '../platform/beep_player.dart';
import '../platform/crash_log.dart';
import 'engine_app_api.dart';
import 'engine_port.dart';
import 'latest_write.dart';
import 'unsupported_commands.dart';

/// The commands the engine supports today. Everything else falls through to
/// [UnsupportedCommands] and answers `unsupported`.
class EngineCommands extends UnsupportedCommands {
  EngineCommands(this.api);
  final EngineAppApi api;
  EnginePort get _e => api.port;

  /// Runs [f] and turns engine errors into the contract's [Rejected].
  Future<Reply> _run(FutureOr<void> Function() f) async {
    try {
      await f();
      return const Ack();
    } on BridgeError catch (e) {
      return Rejected(EngineAppApi.codeOf(e), e.message);
    } on FormatException catch (e) {
      return Rejected(ErrorCode.invalid, e.message);
    } on Object catch (e) {
      return Rejected(ErrorCode.internal, '$e');
    }
  }

  /// As [_run], for commands that create something: [f] returns its ID.
  Future<Reply> _runId(Future<String> Function() f) async {
    String? id;
    final r = await _run(() async => id = await f());
    return r is Ack ? Ack(createdId: id) : r;
  }

  static BigInt _entry(String id) => BigInt.parse(id);

  /// Goes up with everything the listener does that decides what plays. Something slow
  /// from before that has nothing to play any more.
  int _intent = 0;

  Future<Reply> _decide(FutureOr<void> Function() f) {
    _intent++;
    return _run(f);
  }

  final _judging = <String, LatestWrite<Future<void> Function()>>{};

  // ---- diagnostics -----------------------------------------------------------------

  @override
  Future<Reply> runDiagnostics({required String commandId}) async {
    if (api.crashEntries == null) return unsupported;
    await api.refreshDiagnostics();
    return const Ack();
  }

  /// The crash report, redacted, handed to the listener to copy or save.
  @override
  Future<Reply> exportDiagnostics({required String commandId}) async {
    final export = api.exportText;
    if (api.crashEntries == null || export == null) return unsupported;
    try {
      final text = crashReport(
        entries: await api.refreshDiagnostics(details: true),
        appVersion: api.appVersion,
        os: api.osLabel,
        now: DateTime.now(),
      );
      return await export(text)
          ? const Ack()
          : const Rejected(ErrorCode.cancelled);
    } on Object catch (e) {
      return Rejected(ErrorCode.internal, '$e');
    }
  }

  // ---- local folders -------------------------------------------------------------

  /// The phone's own settings page for the app, e.g. to allow music access
  /// after the listener said "Don't allow".
  @override
  Future<Reply> openSystemSetting({
    required String commandId,
    required String setting,
  }) async {
    final open = api.openSetting;
    if (open == null) return unsupported;
    if (!const {
      'localFiles',
      'notifications',
      'batteryOptimisation',
    }.contains(setting)) {
      return const Rejected(ErrorCode.invalid);
    }
    return await open(setting) ? const Ack() : unsupported;
  }

  /// The shell opens the picker; the chosen path goes straight to the engine.
  @override
  Future<Reply> addLocalFolder({required String commandId}) async {
    final pick = api.pickFolder;
    if (pick == null) return unsupported;
    final String? path;
    try {
      path = await pick();
    } on MusicAccessDenied catch (e) {
      return Rejected(ErrorCode.permission_needed, '$e');
    } on Object catch (e) {
      return Rejected(ErrorCode.internal, '$e');
    }
    if (path == null) return const Rejected(ErrorCode.cancelled);
    final chosen = path;
    return _run(() => _e.addLocalFolder(chosen));
  }

  @override
  Future<Reply> removeLocalFolder({
    required String commandId,
    required String folderId,
  }) => _run(() => _e.removeLocalFolder(folderId));

  @override
  Future<Reply> rescanLocalFolder({
    required String commandId,
    required String folderId,
  }) => _run(() => _e.rescanLocalFolder(folderId));

  // ---- headphone tuning -----------------------------------------------------------

  int _headphoneSeq = 0;
  int _suggestSeq = 0;

  /// Lookups running now: the choices show as loading until none are.
  int _lookups = 0;

  Future<Reply> _lookup(Future<void> Function() f) async {
    _lookups++;
    _choices();
    try {
      return await _run(f);
    } finally {
      _lookups--;
      _choices();
    }
  }

  /// Replaces part of the choices shown.
  void _choices({
    String? query,
    List<Headphone>? results,
    List<Headphone>? guesses,
    List<HeadphoneSuggestion>? suggestions,
  }) {
    final c = api.tuningChoices.current;
    api.tuningChoicesValue.set((
      query: query ?? c.query,
      results: results ?? c.results,
      guesses: guesses ?? c.guesses,
      suggestions: suggestions ?? c.suggestions,
      loading: _lookups > 0,
    ));
  }

  /// An empty query loads the guesses for the connected device; the UI sends one when
  /// its page opens.
  @override
  Future<Reply> searchHeadphones({
    required String commandId,
    required String query,
  }) async {
    final q = query.trim();
    final seq = ++_headphoneSeq;
    final output = api.outputs.current.selected;
    // Typing on, or another device connecting, makes this lookup pointless.
    bool stale() =>
        seq != _headphoneSeq || output != api.outputs.current.selected;
    _choices(query: q);
    return _lookup(() async {
      final found = q.isEmpty
          ? await _e.tuningGuess()
          : await _e.tuningSearch(q);
      if (stale()) return;
      final list = [for (final h in found) EngineAppApi.headphoneView(h)];
      q.isEmpty
          ? _choices(guesses: list, results: const [])
          : _choices(results: list);
    });
  }

  @override
  Future<Reply> loadTuningSuggestions({
    required String commandId,
    String? device,
    HeadphoneForm form = HeadphoneForm.inEar,
  }) async {
    final seq = ++_suggestSeq;
    final output = api.outputs.current.selected;
    bool stale() =>
        seq != _suggestSeq || output != api.outputs.current.selected;
    _choices(suggestions: const []);
    return _lookup(() async {
      final found = await _e.tuningSuggest(device, switch (form) {
        HeadphoneForm.inEar => HeadphoneFormDto.inEar,
        HeadphoneForm.earbud => HeadphoneFormDto.earbud,
        HeadphoneForm.overEar => HeadphoneFormDto.overEar,
      });
      if (stale()) return;
      _choices(
        suggestions: [
          for (final s in found)
            (
              name: s.name,
              beforeDb: s.beforeDb,
              afterDb: s.afterDb,
              bassLimited: s.bassLimited,
            ),
        ],
      );
    });
  }

  @override
  Future<Reply> applyTuning({
    required String commandId,
    String? device,
    String? target,
    bool mine = false,
  }) => _run(() => _e.tuningApply(device, target, mine));

  @override
  Future<Reply> setTuningEnabled({
    required String commandId,
    required bool on,
  }) => _run(() => _e.tuningSetEnabled(on));

  @override
  Future<Reply> setTuningMode({
    required String commandId,
    required TuningMode mode,
  }) => _run(
    () => _e.tuningSetMode(switch (mode) {
      TuningMode.normal => TuningModeDto.normal,
      TuningMode.noiseCancelling => TuningModeDto.noiseCancelling,
      TuningMode.transparency => TuningModeDto.transparency,
    }),
  );

  @override
  Future<Reply> compareTuning({
    required String commandId,
    required bool original,
  }) => _run(() => _e.tuningCompare(original));

  @override
  Future<Reply> removeTuning({required String commandId}) =>
      _run(_e.tuningRemove);

  @override
  Future<Reply> startTuningTest({required String commandId}) =>
      _test(_e.tuningTestStart);

  /// Starts a headphone test with the phone's leave to play sound.
  Future<Reply> _test(Future<void> Function() start) async {
    if (!await _mayPlay()) return _noSound;
    return _run(() async {
      try {
        await start();
      } on Object {
        if (!api.testing) await api.focus?.endTest();
        rethrow;
      }
    });
  }

  Future<bool> _mayPlay() async => await api.focus?.beginTest() ?? true;

  static const _noSound = Rejected(
    ErrorCode.unavailable,
    'the phone allows no sound now, for example during a call',
  );
  static const _isInterrupted = Rejected(
    ErrorCode.invalid,
    'the test was interrupted: go on with it first',
  );

  /// For an answer: what was asked about may not have been heard.
  Future<Reply> _answer(FutureOr<void> Function() f) async =>
      api.testInterrupted.current ? _isInterrupted : _run(f);

  @override
  Future<Reply> playTuningTestSide({
    required String commandId,
    required TuningSide side,
  }) => _answer(() => _e.tuningTestPlay(side == TuningSide.b));

  @override
  Future<Reply> answerTuningTest({
    required String commandId,
    required TuningAnswer answer,
  }) => _answer(
    () => _e.tuningTestAnswer(switch (answer) {
      TuningAnswer.a => TuningAnswerDto.a,
      TuningAnswer.b => TuningAnswerDto.b,
      TuningAnswer.same => TuningAnswerDto.same,
    }),
  );

  @override
  Future<Reply> undoTuningTestAnswer({required String commandId}) =>
      _run(_e.tuningTestUndo);

  @override
  Future<Reply> cancelTuningTest({required String commandId}) =>
      _run(_e.tuningTestCancel);

  @override
  Future<Reply> setTuningSpeaker({
    required String commandId,
    required bool speaker,
  }) => _run(() => _e.tuningSetSpeaker(speaker));

  // ---- equalizer -------------------------------------------------------------------

  @override
  Future<Reply> setEq({required String commandId, required bool enabled}) =>
      _run(() => _e.eqSetEnabled(enabled));

  @override
  Future<Reply> selectEqPreset({
    required String commandId,
    required String name,
  }) => _run(() => _e.eqSelect(name));

  @override
  Future<Reply> setEqBand({
    required String commandId,
    required int index,
    required double gainDb,
  }) => _run(() {
    if (index < 0) throw const FormatException('no such band');
    _e.eqSetBand(index, gainDb);
  });

  @override
  Future<Reply> saveCustomEq({required String commandId}) => _run(_e.eqSave);

  @override
  Future<Reply> setPreamp({required String commandId, required double db}) =>
      _run(() => _e.eqSetPreamp(db));

  @override
  Future<Reply> setAutoHeadroom({
    required String commandId,
    required bool on,
  }) => _run(() => _e.eqSetAutoHeadroom(on));

  @override
  Future<Reply> setEqBypass({required String commandId, required bool on}) =>
      _run(() => _e.eqSetBypass(on));

  @override
  Future<Reply> assignEqToOutput({
    required String commandId,
    required String outputId,
    required String profile,
  }) => _run(() => _e.eqAssign(outputId, profile));

  // ---- hearing check ---------------------------------------------------------------

  /// Goes up with every beep, so the end of an older one isn't taken for the newest's.
  int _beepSeq = 0;

  /// Plays the current question's beep; when the check just ended, stops the last one.
  /// If the phone can't play it the check ends: "not heard" would be a wrong answer.
  Future<void> _beep(BeepPlayer beeps) async {
    final seq = ++_beepSeq;
    // Asked for again when the listener goes on.
    if (api.testInterrupted.current) return;
    final wav = _e.hearingBeep();
    if (wav == null) {
      api.setBeepPlaying(false);
      return beeps.stop();
    }
    api.setBeepPlaying(true);
    try {
      await beeps.play(
        wav,
        onDone: () {
          if (seq == _beepSeq) api.setBeepPlaying(false);
        },
      );
    } on Object {
      // Replaced by a newer beep, or the check was closed.
      if (seq != _beepSeq) return;
      api.setBeepPlaying(false);
      _e.hearingCancel();
      await beeps.stop();
      rethrow;
    }
  }

  /// Pauses the music first: it would cover the beeps.
  @override
  Future<Reply> startHearingCheck({required String commandId}) async {
    final beeps = api.beeps;
    if (beeps == null) return unsupported;
    return _test(() async {
      final again = api.checkVolume.running;
      _intent++;
      api.listenerPauses.add(null);
      await api.player.pause();
      try {
        await api.checkVolume.begin();
        _e.hearingStart();
      } on Object {
        if (!again) await api.checkVolume.end();
        rethrow;
      }
      await _beep(beeps);
    });
  }

  @override
  Future<Reply> replayHearingBeep({required String commandId}) async {
    final beeps = api.beeps;
    if (beeps == null) return unsupported;
    if (!api.testInterrupted.current) return _run(() => _beep(beeps));
    // First, while nothing plays: the volume or the headphones may have changed.
    if (!await api.checkVolume.look()) {
      return cancelHearingCheck(commandId: commandId);
    }
    if (!await _mayPlay()) return _noSound;
    return _run(() => _beep(beeps));
  }

  @override
  Future<Reply> answerHearingCheck({
    required String commandId,
    required bool heard,
  }) async {
    final beeps = api.beeps;
    if (beeps == null) return unsupported;
    return _answer(() async {
      _e.hearingAnswer(heard);
      await _beep(beeps);
    });
  }

  /// Back to setting the volume, with its beep.
  Future<void> hearingVolumeChanged() async {
    final beeps = api.beeps;
    if (beeps == null) return;
    await _run(() async {
      _e.hearingVolumeChanged();
      await _beep(beeps);
    });
  }

  @override
  Future<Reply> cancelHearingCheck({required String commandId}) =>
      _run(() async {
        _e.hearingCancel();
        await silenceBeep();
      });

  Future<void> silenceBeep() async {
    _beepSeq++;
    api.setBeepPlaying(false);
    await api.beeps?.stop();
  }

  @override
  Future<Reply> setHearingHelp({required String commandId, required bool on}) =>
      _run(() => _e.hearingSetEnabled(on));

  @override
  Future<Reply> removeHearingCheck({required String commandId}) =>
      _run(_e.hearingRemove);

  // ---- loudness --------------------------------------------------------------------

  @override
  Future<Reply> setLoudnessWarnings({
    required String commandId,
    required bool on,
    required double limitDb,
  }) => _run(() => _e.loudnessSetWarnings(on, limitDb));

  @override
  Future<Reply> dismissLoudnessWarning({required String commandId}) =>
      _run(_e.loudnessDismiss);

  // ---- playback ------------------------------------------------------------------

  /// A track from the search results plays with the rest of the results after
  /// it, so Next keeps going; any other track plays on its own.
  @override
  Future<Reply> play({
    required String commandId,
    String? trackId,
    String? entryId,
  }) => _decide(() async {
    if (entryId != null) return _e.playEntry(_entry(entryId));
    if (trackId == null) throw const FormatException('trackId or entryId');
    final results = api.searchTrackIds;
    final i = results.indexOf(trackId);
    return i >= 0 ? _e.playTracks(results, i) : _e.playTracks([trackId], 0);
  });

  // ---- home ----------------------------------------------------------------------

  int _homeSeq = 0;

  /// Only the newest request says what Home shows.
  @override
  Future<Reply> loadHome({required String commandId}) => _run(() async {
    final seq = ++_homeSeq;
    api.setHomeLoading(true);
    try {
      final home = await _e.home();
      if (seq == _homeSeq) api.applyHome(home);
    } on Object {
      if (seq != _homeSeq) return;
      api.setHomeLoading(false);
      rethrow;
    }
  });

  @override
  Future<Reply> refreshHome({required String commandId}) =>
      loadHome(commandId: commandId);

  @override
  Future<Reply> setTasteLanguages({
    required String commandId,
    required List<String> codes,
  }) => _run(() => api.tasteSetup.setLanguages(codes));

  @override
  Future<Reply> loadTasteArtists({required String commandId}) =>
      _run(() => api.tasteSetup.load());

  @override
  Future<Reply> searchTasteArtists({
    required String commandId,
    required String query,
  }) => _run(() => api.tasteSetup.search(query));

  @override
  Future<Reply> setTasteArtist({
    required String commandId,
    required String artistId,
    required bool on,
  }) => _run(() => api.tasteSetup.setArtist(artistId, on));

  @override
  Future<Reply> finishTasteSetup({required String commandId}) async {
    final r = await _run(() => api.tasteSetup.end(skipped: false));
    // The answers are saved: a home page that can't load now says so itself.
    if (r is Ack) await loadHome(commandId: commandId);
    return r;
  }

  @override
  Future<Reply> skipTasteSetup({required String commandId}) =>
      _run(() => api.tasteSetup.end(skipped: true));

  @override
  Future<Reply> startMoment({
    required String commandId,
    required String text,
  }) => _moment(() => api.momentMode.fromWords(text));

  @override
  Future<Reply> startMomentFromSongs({
    required String commandId,
    required List<String> trackIds,
  }) => _moment(() => api.momentMode.fromSongs(trackIds));

  @override
  Future<Reply> stopMoment({required String commandId}) =>
      _moment(api.momentMode.stop);

  @override
  Future<Reply> previewMoment({
    required String commandId,
    required String text,
  }) async => api.has('moment_mode')
      ? _run(() => api.momentMode.preview(text))
      : unsupported;

  @override
  Future<Reply> setDataSaver({
    required String commandId,
    required DataSaverMode mode,
  }) async => api.has('data_saver')
      ? _run(() => api.dataSaverControl.setMode(mode))
      : unsupported;

  @override
  Future<Reply> setWifiOnly({
    required String commandId,
    required bool on,
  }) async => api.has('data_saver')
      ? _run(() => api.dataSaverControl.setWifiOnly(on))
      : unsupported;

  /// Home's first row is the moment's while it is on, so home follows.
  Future<Reply> _moment(FutureOr<void> Function() change) async {
    if (!api.has('moment_mode')) return unsupported;
    final r = await _run(change);
    if (r is Ack && api.home.current.isNotEmpty) {
      unawaited(loadHome(commandId: 'moment'));
    }
    return r;
  }

  @override
  Future<Reply> setMixRatio({
    required String commandId,
    required int familiarPercent,
  }) async {
    if (familiarPercent < 0 || familiarPercent > 100) {
      return const Rejected(ErrorCode.invalid);
    }
    final r = await _run(() {
      _e.setFamiliarPercent(familiarPercent);
      api.sessionValue.set(EngineAppApi.sessionView(familiarPercent));
    });
    if (r is Ack && api.home.current.isNotEmpty) {
      unawaited(loadHome(commandId: commandId));
    }
    return r;
  }

  // ---- albums, artists, playlists -------------------------------------------------

  Future<List<String>> _load(String kind, String id) async {
    if (kind == 'album') {
      api.applyAlbum(id, await _e.album(id));
    } else {
      final p = await _e.playlist(id);
      if (api.playlists.contains(id)) {
        // Opening an online playlist that is kept also updates the kept copy.
        await api.playlists.load();
      } else {
        api.applyPlaylist(id, p);
      }
    }
    return api.collectionTrackIds(kind, id) ?? const [];
  }

  @override
  Future<Reply> openAlbum({
    required String commandId,
    required String albumId,
  }) => _run(() => _load('album', albumId));

  @override
  Future<Reply> openPlaylist({
    required String commandId,
    required String playlistId,
  }) => _run(() => _load('playlist', playlistId));

  @override
  Future<Reply> openArtist({
    required String commandId,
    required String artistId,
  }) => _run(() async => api.applyArtist(artistId, await _e.artist(artistId)));

  @override
  Future<Reply> playCollection({
    required String commandId,
    required String kind,
    required String id,
    required int startIndex,
    required bool shuffle,
  }) async {
    final known = switch (kind) {
      'search' => api.searchTrackIds,
      'liked' => api.liked.toList(),
      'homeShelf' => api.homeShelfTrackIds(id),
      'playlist' when id == offlineLibraryId => api.saved.toList(),
      'playlist' || 'album' => api.collectionTrackIds(kind, id),
      _ => null,
    };
    if (known == null && kind != 'playlist' && kind != 'album') {
      return unsupported;
    }
    final intent = ++_intent;
    return _run(() async {
      // Play an album or playlist that hasn't been opened yet: open it first.
      List<String> ids;
      try {
        ids = known ?? await _load(kind, id);
      } on Object {
        if (intent != _intent) return; // Nobody waits for it any more.
        rethrow;
      }
      if (intent != _intent) return;
      await _e.playTracks(ids, startIndex);
      if (kind == 'playlist' &&
          intent == _intent &&
          api.playlists.hasGroups(id)) {
        _e.queueGroupLikePlaylist(id);
        api.refreshQueue();
      }
      // Another queue may be there by now.
      if (shuffle && intent == _intent) _e.queueSetShuffle(true, api.revision);
    });
  }

  @override
  Future<Reply> pause({required String commandId}) {
    if (!commandId.startsWith(AudioFocus.idPrefix)) {
      api.listenerPauses.add(null);
    }
    return _decide(_e.pause);
  }

  @override
  Future<Reply> resume({required String commandId}) async {
    // Going on with a listening test.
    if (api.testInterrupted.current &&
        api.tuning.current.test != null &&
        !await _mayPlay()) {
      return _noSound;
    }
    // After a call the music goes on, unless the listener chose something meanwhile.
    return commandId.startsWith(AudioFocus.idPrefix)
        ? _run(_e.resume)
        : _decide(_e.resume);
  }

  @override
  Future<Reply> seek({required String commandId, required int ms}) =>
      _seek(ms < 0 ? 0 : ms);

  Future<Reply> _seek(int ms) => _run(() {
    _e.seek(ms);
    api.soughtTo(ms);
  });

  @override
  Future<Reply> seekBy({required String commandId, required int ms}) {
    final p = api.playback.current;
    final target = (p.positionMs + ms).clamp(
      0,
      p.durationMs > 0 ? p.durationMs : 1 << 31,
    );
    return _seek(target);
  }

  @override
  Future<Reply> next({required String commandId}) => _decide(_e.next);
  @override
  Future<Reply> previous({required String commandId}) => _decide(_e.previous);

  @override
  Future<Reply> setVolume({required String commandId, required int volume}) =>
      _run(() => api.chooseVolume(volume));

  // ---- queue ---------------------------------------------------------------------

  @override
  Future<Reply> playNext({
    required String commandId,
    required int expectedRevision,
    required String trackId,
  }) => _run(() => _e.queuePlayNext(trackId, expectedRevision));
  @override
  Future<Reply> addToQueue({
    required String commandId,
    required int expectedRevision,
    required List<String> trackIds,
  }) => _run(() => _e.queueAdd(trackIds, expectedRevision));
  @override
  Future<Reply> insertAfter({
    required String commandId,
    required int expectedRevision,
    required String entryId,
    required List<String> trackIds,
  }) => _run(
    () => _e.queueInsertAfter(_entry(entryId), trackIds, expectedRevision),
  );
  @override
  Future<Reply> addCollectionToQueue({
    required String commandId,
    required String kind,
    required String id,
    String? afterEntryId,
  }) async {
    final after = afterEntryId == null ? null : _entry(afterEntryId);
    if (id == offlineLibraryId) {
      final ids = api.saved.toList();
      if (ids.isEmpty) return const Rejected(ErrorCode.not_found);
      return _run(
        () => after == null
            ? _e.queueAdd(ids, api.revision)
            : _e.queueInsertAfter(after, ids, api.revision),
      );
    }
    if (kind != 'album' && kind != 'playlist') return unsupported;
    return _run(
      () => _e.queueAddCollection(id, isAlbum: kind == 'album', after: after),
    );
  }

  @override
  Future<Reply> setQueuePoint({
    required String commandId,
    required int expectedRevision,
    required QueuePoint? point,
  }) => _run(
    () => _e.queueSetPoint(switch (point) {
      null => null,
      (:final entryId, kind: QueuePointKind.stopAfter) =>
        QueuePointDto.stopAfter(_entry(entryId)),
      (:final entryId, kind: QueuePointKind.loopTo) => QueuePointDto.loopTo(
        _entry(entryId),
      ),
      (:final entryId, kind: QueuePointKind.stopAfterGroup) =>
        QueuePointDto.stopAfterGroup(_groupOf(entryId)),
      (:final entryId, kind: QueuePointKind.loopGroup) =>
        QueuePointDto.loopGroup(_groupOf(entryId)),
    }, expectedRevision),
  );

  BigInt _groupOf(String entryId) {
    for (final g in api.queue.current.groups) {
      if (g.entryIds.contains(entryId)) return _entry(g.groupId);
    }
    throw const FormatException('this song is in no group');
  }

  @override
  Future<Reply> linkPlaylist({
    required String commandId,
    required String playlistId,
  }) => _runId(() async => '${await _e.linkPlaylist(playlistId)}');
  @override
  Future<Reply> unlinkPlaylist({
    required String commandId,
    required int expectedRevision,
    required String linkId,
  }) => _run(() => _e.unlinkPlaylist(_entry(linkId), expectedRevision));
  @override
  Future<Reply> moveLinkedPlaylist({
    required String commandId,
    required int expectedRevision,
    required String linkId,
    required int toIndex,
  }) => _run(
    () => _e.moveLinkedPlaylist(_entry(linkId), toIndex, expectedRevision),
  );
  @override
  Future<Reply> remove({
    required String commandId,
    required int expectedRevision,
    required String entryId,
  }) => _run(() => _e.queueRemove(_entry(entryId), expectedRevision));
  @override
  Future<Reply> move({
    required String commandId,
    required int expectedRevision,
    required String entryId,
    required int toIndex,
  }) => _run(() => _e.queueMove(_entry(entryId), toIndex, expectedRevision));
  @override
  Future<Reply> moveEntries({
    required String commandId,
    required int expectedRevision,
    required List<String> entryIds,
    required int toIndex,
  }) => _run(
    () => _e.queueMoveEntries(
      [for (final x in entryIds) _entry(x)],
      toIndex,
      expectedRevision,
    ),
  );
  @override
  Future<Reply> removeEntries({
    required String commandId,
    required int expectedRevision,
    required List<String> entryIds,
  }) => _run(
    () => _e.queueRemoveEntries([
      for (final x in entryIds) _entry(x),
    ], expectedRevision),
  );
  @override
  Future<Reply> undoQueueEdit({
    required String commandId,
    required int expectedRevision,
  }) => _run(() => _e.queueUndoEdit(expectedRevision));
  @override
  Future<Reply> groupEntries({
    required String commandId,
    required int expectedRevision,
    required List<String> entryIds,
    QueuePointKind? point,
  }) => _runId(() async {
    final then = switch (point) {
      null => GroupPointDto.none,
      QueuePointKind.stopAfterGroup => GroupPointDto.stopAfter,
      QueuePointKind.loopGroup => GroupPointDto.loop,
      _ => throw const FormatException('not a point for a group'),
    };
    final ids = [for (final x in entryIds) _entry(x)];
    return '${_e.queueGroup(ids, then, expectedRevision)}';
  });
  @override
  Future<Reply> renameGroup({
    required String commandId,
    required int expectedRevision,
    required String groupId,
    required String name,
  }) =>
      _run(() => _e.queueRenameGroup(_entry(groupId), name, expectedRevision));
  @override
  Future<Reply> shuffleEntries({
    required String commandId,
    required int expectedRevision,
    required List<String> entryIds,
  }) => _run(
    () => _e.queueShuffleEntries([
      for (final x in entryIds) _entry(x),
    ], expectedRevision),
  );
  @override
  Future<Reply> ungroup({
    required String commandId,
    required int expectedRevision,
    required String groupId,
    List<String>? entryIds,
  }) => _run(
    () => _e.queueUngroup(
      _entry(groupId),
      entryIds == null ? null : [for (final x in entryIds) _entry(x)],
      expectedRevision,
    ),
  );
  @override
  Future<Reply> pinEntry({
    required String commandId,
    required String entryId,
    required bool on,
    required int expectedRevision,
  }) => _run(() => _e.queuePin(_entry(entryId), on, expectedRevision));
  @override
  Future<Reply> setRepeat({
    required String commandId,
    required int expectedRevision,
    required Repeat repeat,
  }) => _run(
    () => _e.queueSetRepeat(switch (repeat.mode) {
      RepeatMode.off => const RepeatDto.off(),
      RepeatMode.one => const RepeatDto.one(),
      RepeatMode.all => const RepeatDto.all(),
      RepeatMode.count => RepeatDto.count(repeat.count ?? 1),
    }, expectedRevision),
  );
  @override
  Future<Reply> setShuffle({
    required String commandId,
    required int expectedRevision,
    required Shuffle mode,
  }) async {
    if (mode == Shuffle.albums) return unsupported;
    return _run(
      () => _e.queueSetShuffle(mode == Shuffle.tracks, expectedRevision),
    );
  }

  @override
  Future<Reply> setEndBehaviour({
    required String commandId,
    required int expectedRevision,
    required EndBehaviour behaviour,
    String? playlistId,
  }) => _run(
    () => _e.queueSetEndBehaviour(switch (behaviour) {
      EndBehaviour.stop => const EndBehaviourDto.stop(),
      EndBehaviour.continueRadio => const EndBehaviourDto.radio(),
      EndBehaviour.playFallbackPlaylist => EndBehaviourDto.fallback(
        playlistId ?? (throw const FormatException('playlistId')),
      ),
    }, expectedRevision),
  );
  @override
  Future<Reply> clearQueue({
    required String commandId,
    required int expectedRevision,
  }) => _decide(() => _e.queueClear(expectedRevision));

  // ---- playlists -----------------------------------------------------------------

  Future<Reply> _edit(String id, FutureOr<void> Function(EnginePort e) change) {
    if (id == offlineLibraryId) {
      return Future.value(const Rejected(ErrorCode.invalid));
    }
    return _run(() => api.playlists.edit((e) async => change(e)));
  }

  /// Folders come later, so a playlist can't be made in one yet.
  @override
  Future<Reply> createPlaylist({
    required String commandId,
    required String name,
    String? folderId,
    List<String> trackIds = const [],
  }) async => folderId != null
      ? unsupported
      : _runId(
          () => api.playlists.edit((e) => e.createPlaylist(name, trackIds)),
        );
  @override
  Future<Reply> renamePlaylist({
    required String commandId,
    required String id,
    required String name,
    required int expectedRevision,
  }) => _edit(id, (e) {
    api.playlists.check(id, expectedRevision);
    e.renamePlaylist(id, name);
  });
  @override
  Future<Reply> setPlaylistDescription({
    required String commandId,
    required String id,
    required String text,
    required int expectedRevision,
  }) => _edit(id, (e) {
    api.playlists.check(id, expectedRevision);
    e.setPlaylistDescription(id, text);
  });
  @override
  Future<Reply> deletePlaylist({
    required String commandId,
    required String id,
    required int expectedRevision,
  }) async => id == offlineLibraryId
      ? const Rejected(ErrorCode.invalid)
      : await _run(() => api.playlists.delete(id, expectedRevision));
  @override
  Future<Reply> addToPlaylist({
    required String commandId,
    required String id,
    required List<String> trackIds,
    required int expectedRevision,
  }) => _edit(id, (e) => e.addToPlaylist(id, trackIds, expectedRevision));
  @override
  Future<Reply> removeFromPlaylist({
    required String commandId,
    required String id,
    required List<String> entryIds,
    required int expectedRevision,
  }) => _edit(
    id,
    (e) => e.removeFromPlaylist(id, [
      for (final x in entryIds) int.parse(x),
    ], expectedRevision),
  );
  @override
  Future<Reply> movePlaylistEntry({
    required String commandId,
    required String id,
    required String entryId,
    required int toIndex,
    required int expectedRevision,
  }) => _edit(
    id,
    (e) =>
        e.movePlaylistEntry(id, int.parse(entryId), toIndex, expectedRevision),
  );
  @override
  Future<Reply> movePlaylistEntries({
    required String commandId,
    required String id,
    required List<String> entryIds,
    required int toIndex,
    required int expectedRevision,
  }) => _edit(
    id,
    (e) => e.movePlaylistEntries(
      id,
      [for (final x in entryIds) int.parse(x)],
      toIndex,
      expectedRevision,
    ),
  );
  @override
  Future<Reply> shufflePlaylistEntries({
    required String commandId,
    required String id,
    required List<String> entryIds,
    required int expectedRevision,
  }) => _edit(
    id,
    (e) => e.shufflePlaylistEntries(id, [
      for (final x in entryIds) int.parse(x),
    ], expectedRevision),
  );
  @override
  Future<Reply> groupPlaylistEntries({
    required String commandId,
    required String id,
    required List<String> entryIds,
    required int expectedRevision,
  }) async {
    String? group;
    final r = await _edit(id, (e) {
      final ids = [for (final x in entryIds) int.parse(x)];
      group = '${e.groupPlaylistEntries(id, ids, expectedRevision)}';
    });
    return r is Ack ? Ack(createdId: group) : r;
  }

  @override
  Future<Reply> ungroupPlaylistEntries({
    required String commandId,
    required String id,
    required String groupId,
    List<String>? entryIds,
    required int expectedRevision,
  }) => _edit(
    id,
    (e) => e.ungroupPlaylistEntries(
      id,
      _entry(groupId),
      entryIds == null ? null : [for (final x in entryIds) int.parse(x)],
      expectedRevision,
    ),
  );
  @override
  Future<Reply> renamePlaylistGroup({
    required String commandId,
    required String id,
    required String groupId,
    required String name,
    required int expectedRevision,
  }) => _edit(
    id,
    (e) => e.renamePlaylistGroup(id, _entry(groupId), name, expectedRevision),
  );
  @override
  Future<Reply> undoPlaylistEdit({
    required String commandId,
    required String id,
    required int expectedRevision,
  }) => _edit(id, (e) => e.undoPlaylistEdit(id, expectedRevision));
  @override
  Future<Reply> duplicatePlaylist({
    required String commandId,
    required String id,
    required int expectedRevision,
  }) async => id == offlineLibraryId
      ? const Rejected(ErrorCode.invalid)
      : await _runId(() => api.playlists.edit((e) => e.duplicatePlaylist(id)));
  @override
  Future<Reply> addPlaylistToLibrary({
    required String commandId,
    required String playlistId,
  }) => _edit(playlistId, (e) => e.followPlaylist(playlistId));
  @override
  Future<Reply> removePlaylistFromLibrary({
    required String commandId,
    required String playlistId,
  }) => _edit(playlistId, (e) => e.unfollowPlaylist(playlistId));

  /// Only deleting a playlist can be undone so far.
  @override
  Future<Reply> undo({
    required String commandId,
    required String noticeId,
  }) async {
    var found = false;
    final r = await _run(
      () async => found = await api.playlists.undo(noticeId),
    );
    return r is Ack && !found ? const Rejected(ErrorCode.not_found) : r;
  }

  @override
  Future<Reply> dismiss({
    required String commandId,
    required String noticeId,
  }) => _run(() => api.dismissNotice(noticeId));

  // ---- search --------------------------------------------------------------------

  /// `all` shows songs plus albums and artists; `videos` isn't separate yet.
  static List<SearchKindDto>? _kinds(SearchKind k) => switch (k) {
    SearchKind.all => [
      SearchKindDto.tracks,
      SearchKindDto.albums,
      SearchKindDto.artists,
    ],
    SearchKind.songs => [SearchKindDto.tracks],
    SearchKind.albums => [SearchKindDto.albums],
    SearchKind.artists => [SearchKindDto.artists],
    SearchKind.playlists => [SearchKindDto.playlists],
    SearchKind.videos => null,
  };

  int _searchSeq = 0;

  @override
  Future<Reply> search({
    required String commandId,
    required String query,
    SearchKind kind = SearchKind.all,
  }) async {
    final q = query.trim();
    final kinds = _kinds(kind);
    if (kinds == null) return unsupported;
    // Also for an empty search: what is still on its way must not fill the cleared page.
    final seq = ++_searchSeq;
    if (q.isEmpty) {
      api.applySearch(const [], query: '', kind: kind, append: false);
      return const Ack();
    }
    api.setSearchLoading(q, kind);
    // Wait for typing to pause. A newer keystroke supersedes this search before
    // it reaches the provider, so only the finished query is searched and
    // remembered.
    if (api.searchPause > Duration.zero) {
      await Future<void>.delayed(api.searchPause);
      if (seq != _searchSeq) return const Ack();
    }
    return _run(() async {
      final pages = await Future.wait([for (final k in kinds) _e.search(q, k)]);
      // A newer search started while this one ran: drop these results.
      if (seq != _searchSeq) return;
      api.applySearch(
        pages.first,
        extra: pages.skip(1).expand((p) => p).toList(),
        query: q,
        kind: kind,
        append: false,
      );
      api.rememberSearch(q);
    });
  }

  @override
  Future<Reply> loadMore({
    required String commandId,
    required LoadTarget target,
  }) async {
    if (target.kind != 'search') return unsupported;
    final s = api.search.current;
    final kinds = _kinds(s.kind);
    if (kinds == null || api.searchCont.isEmpty) return const Ack();
    final seq = _searchSeq;
    return _run(() async {
      // Pages continue the song results; albums and artists come in one page.
      final k = kinds.first;
      final pages = await Future.wait([
        for (final MapEntry(key: source, value: cont) in api.searchCont.entries)
          _e.search(s.query, k, source: source, continuation: cont),
      ]);
      if (seq != _searchSeq) return;
      api.applySearch(
        pages.expand((p) => p).toList(),
        query: s.query,
        kind: s.kind,
        append: true,
      );
    });
  }

  @override
  Future<Reply> clearRecentSearches({required String commandId}) async {
    api.recentSearchesValue.set(const []);
    return const Ack();
  }

  @override
  Future<Reply> removeRecentSearch({
    required String commandId,
    required String query,
  }) async {
    api.recentSearchesValue.set(
      api.recentSearches.current.where((q) => q != query).toList(),
    );
    return const Ack();
  }

  // ---- likes, blocks, saving -------------------------------------------------------

  @override
  Future<Reply> like({required String commandId, required String trackId}) =>
      _run(() async {
        await _judge(trackId, () async {
          await _e.like(trackId);
          await api.likeChanged(trackId, on: true);
          api.playlists.markDisliked(trackId, false);
          // Also gone for other uploads of the recording.
          api.playlists.loadDisliked();
        });
        if (!api.isLiked(trackId)) return;
        await _know(trackId);
        api.republishTracks();
      });
  @override
  Future<Reply> dislike({required String commandId, required String trackId}) =>
      _run(
        () => _judge(trackId, () async {
          await _e.dislike(trackId);
          // In a moment it counts only there, so the like stays.
          if (!api.momentMode.isOn) await api.likeChanged(trackId, on: false);
          api.playlists.markDisliked(trackId, true);
          // What they played or like is their own, and not a suggestion.
          api.takeOffHome(
            trackId,
            (row) => row != 'me:recent' && row != 'me:liked',
          );
        }),
      );
  @override
  Future<Reply> undislike({
    required String commandId,
    required String trackId,
  }) => _run(
    () => _judge(trackId, () async {
      _e.undislike(trackId);
      api.playlists.markDisliked(trackId, false);
    }),
  );
  @override
  Future<Reply> unlike({required String commandId, required String trackId}) =>
      _run(
        () => _judge(trackId, () async {
          await _e.unlike(trackId);
          await api.likeChanged(trackId, on: false);
        }),
      );

  /// One at a time for each song, so the last tap is what is stored.
  Future<void> _judge(String trackId, Future<void> Function() change) async {
    final writes = _judging.putIfAbsent(trackId, LatestWrite.new);
    try {
      await writes.write(
        change,
        (change) => change(),
        done: (_) => api.republishTracks(),
      );
    } finally {
      if (!writes.busy) _judging.remove(trackId);
    }
  }

  @override
  Future<Reply> blockTrack({
    required String commandId,
    required String trackId,
  }) => _run(() {
    api.blocked[trackId] = _e.blockTrack(trackId);
    api.blockedAt.putIfAbsent(
      trackId,
      () => DateTime.now().millisecondsSinceEpoch,
    );
    api.publishBlocks();
    api.takeOffHome(trackId, (row) => row != 'me:liked');
    unawaited(api.loadTrackDetails([trackId]));
  });
  @override
  Future<Reply> unblock({required String commandId, required String blockId}) =>
      _run(() {
        final id = int.parse(blockId);
        _e.unblock(id);
        api.blocked.removeWhere((_, v) => v == id);
        api.blockedAt.removeWhere((t, _) => !api.blocked.containsKey(t));
        api.publishBlocks();
      });

  /// Saves the audio for offline play. Extras (lyrics, artwork files) come with
  /// the downloads work.
  /// Empties the streamed-song cache; saved songs stay.
  @override
  Future<Reply> clearTemporaryCache({required String commandId}) =>
      _run(_e.clearCache);

  @override
  Future<Reply> save({required String commandId, required String trackId}) =>
      _run(() async {
        await _e.saveTrack(trackId);
        api.saved.add(trackId);
        await _know(trackId);
        api.republishTracks();
      });

  Future<void> _know(String trackId) async {
    if (!api.tracks.containsKey(trackId)) {
      api.remember([await _e.track(trackId)]);
    }
  }

  // ---- features the listener may turn off ------------------------------------------

  @override
  Future<Reply> setFeature({
    required String commandId,
    required String id,
    required bool on,
  }) async {
    if (!api.features.current.any((f) => f.id == id)) return unsupported;
    return _run(() => api.setLyrics(on));
  }

  // ---- UI preferences ------------------------------------------------------------

  @override
  Future<Reply> setUiPref({
    required String commandId,
    required String key,
    required Object value,
  }) => _run(() {
    _e.setUiPref(key, jsonEncode(value));
    api.uiPrefsValue.set(
      Map.unmodifiable({...api.uiPrefs.current, key: value}),
    );
  });

  @override
  Future<Reply> removeUiPref({
    required String commandId,
    required String key,
  }) => _run(() {
    _e.setUiPref(key, null);
    api.uiPrefsValue.set(
      Map.unmodifiable({...api.uiPrefs.current}..remove(key)),
    );
  });

  // ---- app updates ---------------------------------------------------------------

  @override
  Future<Reply> checkForUpdate({required String commandId}) async {
    final u = api.updater;
    if (u == null || !u.supported) return unsupported;
    return _run(u.check);
  }

  @override
  Future<Reply> openUpdate({required String commandId}) async {
    final u = api.updater;
    if (u == null || !u.supported) return unsupported;
    if (u.view.availableVersion == null) {
      return const Rejected(ErrorCode.not_found, 'No update available');
    }
    return _run(u.open);
  }

  @override
  Future<Reply> setUpdateChannel({
    required String commandId,
    required String channel,
  }) async {
    final u = api.updater;
    if (u == null) return unsupported;
    if (channel != 'stable' && channel != 'beta') {
      return Rejected(ErrorCode.invalid, 'Unknown channel: $channel');
    }
    return _run(() async {
      _e.setUiPref(EngineAppApi.updateChannelPref, jsonEncode(channel));
      api.uiPrefsValue.set(
        Map.unmodifiable({
          ...api.uiPrefs.current,
          EngineAppApi.updateChannelPref: channel,
        }),
      );
      await u.setChannel(channel);
    });
  }
}
