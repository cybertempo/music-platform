import 'package:app_api/app_api.dart';
import 'package:app_api/testing/fake_app_api.dart';
import 'package:test/test.dart';

void main() {
  late FakeAppApi f;
  setUp(() {
    f = FakeAppApi();
  });
  tearDown(() => f.dispose());
  test(
    'duplicate recordings use unique entry IDs and stale edits are rejected',
    () async {
      final first = f.queue.current.entries.first;
      await f.commands.playNext(
        commandId: 'a',
        trackId: first.track.trackId,
        expectedRevision: 0,
      );
      expect(f.queue.current.entries[1].entryId, isNot(first.entryId));
      final result = await f.commands.remove(
        commandId: 'b',
        entryId: first.entryId,
        expectedRevision: 0,
      );
      expect((result as Rejected).reason, ErrorCode.stale_revision);
    },
  );
  test('offline failure does not replace the current recording', () async {
    await f.commands.unsavePlaylist(commandId: 'unpin', playlistId: 'drive');
    f.setOffline(true);
    final before = f.playback.current;
    expect(
      (await f.commands.play(commandId: 'c', trackId: 't1') as Rejected).reason,
      ErrorCode.offline,
    );
    expect(f.playback.current, before);
  });
  test(
    'playlist pins are independent and import leaves offline totals alone',
    () async {
      expect(f.downloads.current.tiles.last.ready, 38);
      await f.commands.savePlaylist(commandId: 'pin', playlistId: 'slow');
      await f.commands.unsavePlaylist(commandId: 'unpin', playlistId: 'drive');
      expect(f.downloads.current.tiles.first.ready, 3);
      await f.commands.unsavePlaylist(commandId: 'last', playlistId: 'slow');
      expect(
        f.downloads.current.tiles.single.items.single.pinReasons.manual,
        isTrue,
      );
      final snapshot = f.downloads.current;
      await f.commands.previewImport(
        commandId: 'preview',
        link: 'https://example.invalid/playlist',
      );
      final p = f.importPreview.current!;
      await f.commands.addImportToLibrary(
        commandId: 'add',
        previewId: p.previewId,
        localName: 'From a friend',
      );
      expect(f.library.current.playlists.last.title, 'From a friend');
      expect(f.downloads.current, snapshot);
    },
  );
  test('EQ shows what is applied, risky and unsaved', () async {
    await f.commands.setEqBand(commandId: 'u1', index: 0, gainDb: 6);
    var e = f.eq.current;
    expect((e.appliedPreampDb, e.mayDistort, e.unsaved), (-6.0, false, true));
    expect(e.response.first.hz, closeTo(20, .01));
    expect(e.response.last.hz, closeTo(20000, 1));
    await f.commands.setAutoHeadroom(commandId: 'u2', on: false);
    await f.commands.saveCustomEq(commandId: 'u3');
    e = f.eq.current;
    expect((e.appliedPreampDb, e.mayDistort, e.unsaved), (0.0, true, false));
    expect(e.presetNames.last, 'Custom');
  });
  test('EQ edits survive bypass and reject invalid bands', () async {
    await f.commands.selectEqPreset(commandId: 'e1', name: 'Bass boost');
    final previous = f.eq.current;
    await f.commands.setEqBand(commandId: 'e2', index: 1, gainDb: -2);
    await f.commands.setEqBypass(commandId: 'e3', on: true);
    expect(previous.bandGains[1], 6);
    expect(f.eq.current.bandGains[1], -2);
    expect(f.eq.current.bypass, isTrue);
    expect(
      await f.commands.setEqBand(commandId: 'e4', index: 10, gainDb: 1),
      isA<Rejected>(),
    );
  });
  test(
    'extras default on, apply flag affects old songs without changing audio',
    () async {
      expect(f.downloadSettings.current.extras.values, everyElement(true));
      expect(f.downloadSettings.current.extras.length, 6);
      final ready = f.downloads.current.tiles.first.ready;
      await f.commands.setOfflineExtra(
        commandId: 'f1',
        kind: ExtraKind.artwork,
        on: false,
        applyToExisting: false,
      );
      expect(f.offlineExtras('t2').current.first.state, ExtraState.ready);
      await f.commands.setOfflineExtra(
        commandId: 'f2',
        kind: ExtraKind.artwork,
        on: false,
        applyToExisting: true,
      );
      expect(f.offlineExtras('t2').current.first.state, ExtraState.off);
      expect(f.downloads.current.tiles.first.ready, ready);
    },
  );
  test('later Pulse is unsupported', () async {
    expect(
      (await f.commands.setPulseMode(
        commandId: 'd',
        mode: PulseMode.periodic,
      ) as Rejected).reason,
      ErrorCode.unsupported,
    );
  });

  test('removal advances current and creation returns IDs', () async {
    final q = f.queue.current;
    await f.commands.remove(
      commandId: 'cut',
      expectedRevision: q.revision,
      entryId: q.entries.first.entryId,
    );
    expect(f.playback.current.entryId, q.entries[1].entryId);
    final a = await f.commands.createPlaylist(
      commandId: 'new',
      name: 'Evenings',
    ) as Ack;
    expect(a.createdId, f.library.current.playlists.last.playlistId);
    final b = await f.commands.like(
      commandId: 'like',
      trackId: q.entries.first.track.trackId,
    ) as Ack;
    expect(b.createdId, isNotNull);
  });

  test('Offline Library is first, computed, and rejects mutations', () async {
    final tile = f.downloads.current.tiles.first;
    expect(tile.playlistId, 'offline:library');
    expect(tile.ready, 38);
    for (final r in [
      await f.commands.renamePlaylist(
        commandId: 'r',
        id: offlineLibraryId,
        name: 'oops',
        expectedRevision: 0,
      ),
      await f.commands.deletePlaylist(
        commandId: 'd',
        id: offlineLibraryId,
        expectedRevision: 0,
      ),
      await f.commands.movePlaylistEntry(
        commandId: 'm',
        id: offlineLibraryId,
        entryId: 'a',
        toIndex: 1,
        expectedRevision: 0,
      ),
      await f.commands.unsavePlaylist(
        commandId: 'u',
        playlistId: offlineLibraryId,
      ),
    ]) {
      expect((r as Rejected).reason, ErrorCode.invalid);
    }
    expect(f.downloads.current.tiles.first, tile);
  });
  test('outage allows pins, local files and Navidrome without retrying the provider', () async {
    await f.commands.unsavePlaylist(commandId: 'u', playlistId: 'drive');
    await f.commands.save(commandId: 'pin', trackId: 't0');
    f.setProviderOutage(
      SourceDownReason.blocked_by_provider,
      retryAfter: 123456,
    );
    for (final id in ['t0', 't2', 't38']) {
      expect(await f.commands.play(commandId: id, trackId: id), isA<Ack>());
    }
    final reply =
        await f.commands.play(commandId: 'down', trackId: 't1') as Rejected;
    expect(reply.reason, ErrorCode.blocked_by_provider);
    expect(reply.retryAfter, 123456);
    expect(f.playback.current.track!.trackId, 't38');
  });
  test('M3 waveform reads and command remain unsupported', () async {
    expect(f.waveform('t0').current, isA<Unsupported<Waveform>>());
    expect(f.waveformDetail.current, isA<Unsupported<WaveformDetail>>());
    expect(
      (await f.commands.loadWaveformDetail(
        commandId: 'w',
        trackId: 't0',
        startMs: 0,
        endMs: 1000,
        points: 100,
      ) as Rejected).reason,
      ErrorCode.unsupported,
    );
  });
  test(
    'search pages keep filters and unique recording and media identities',
    () async {
      for (final kind in [
        SearchKind.all,
        SearchKind.songs,
        SearchKind.artists,
        SearchKind.albums,
        SearchKind.playlists,
      ]) {
        await f.commands.search(commandId: kind.name, query: '', kind: kind);
        await f.search.changes.firstWhere((s) => !s.loading);
        expect(f.search.current.hasMore, true);
        for (int i = 0; i < 6 && f.search.current.hasMore; i++) {
          await f.commands.loadMore(
            commandId: '$kind-$i',
            target: LoadTarget.search,
          );
        }
        final s = f.search.current;
        expect(s.kind, kind);
        expect(s.hasMore, false);
        expect(
          s.groups.map((g) => g.recordingId).toSet().length,
          s.groups.length,
        );
        expect(
          s.items.map((v) => (v.kind, v.id)).toSet().length,
          s.items.length,
        );
        await f.commands.loadMore(
          commandId: 'end-$kind',
          target: LoadTarget.search,
        );
        expect(f.search.current, s);
      }
    },
  );
  test(
    'volume is an integer percentage and EQ accepts half steps only',
    () async {
      for (final n in [0, 1, 50, 100]) {
        expect(
          await f.commands.setVolume(commandId: 'v$n', volume: n),
          isA<Ack>(),
        );
        expect(f.playback.current.volume, n);
      }
      expect(
        await f.commands.setVolume(commandId: 'high', volume: 101),
        isA<Rejected>(),
      );
      expect(
        await f.commands.setEqBand(commandId: 'half', index: 0, gainDb: -1.5),
        isA<Ack>(),
      );
      expect(
        await f.commands.setEqBand(
          commandId: 'quarter',
          index: 0,
          gainDb: 0.25,
        ),
        isA<Rejected>(),
      );
    },
  );
  test(
    'a tuning belongs to its mode and can be compared and removed',
    () async {
      final c = f.commands;
      expect(await c.applyTuning(commandId: '1'), isA<Rejected>());
      await c.applyTuning(
        commandId: '2',
        device: 'Studio One',
        target: 'Reference Open',
      );
      expect(f.tuning.current.enabled, isTrue);
      expect(f.tuning.current.current?.target, 'Reference Open');
      await c.compareTuning(commandId: '3', original: true);
      expect(f.tuning.current.comparing, isTrue);
      await c.setTuningMode(commandId: '4', mode: TuningMode.noiseCancelling);
      expect(f.tuning.current.current, isNull);
      expect(f.tuning.current.comparing, isFalse);
      await c.setTuningMode(commandId: '5', mode: TuningMode.normal);
      await c.removeTuning(commandId: '6');
      expect(f.tuning.current.savedModes, isEmpty);
      expect(f.tuning.current.enabled, isFalse);
    },
  );
  test(
    'the listening test ends with an estimate, or changes nothing',
    () async {
      final c = f.commands;
      Future<void> take(TuningAnswer last) async {
        await c.startTuningTest(commandId: 's');
        while (f.tuning.current.test != null) {
          final t = f.tuning.current.test!;
          await c.answerTuningTest(
            commandId: 'a',
            answer: t.round + 1 == t.rounds ? last : TuningAnswer.a,
          );
        }
      }

      await take(TuningAnswer.a);
      expect(f.tuning.current.lastTestApplied, isFalse);
      expect(f.tuning.current.current, isNull);
      await take(TuningAnswer.b);
      expect(f.tuning.current.lastTestApplied, isTrue);
      expect(f.tuning.current.current?.estimate, isTrue);
      expect(f.tuning.current.hasTaste, isFalse);

      // On a measured device it finds the listener's own sound instead.
      await c.applyTuning(commandId: 'm', device: 'Studio One');
      await take(TuningAnswer.b);
      expect(f.tuning.current.current?.mine, isTrue);
      expect(f.tuning.current.current?.estimate, isFalse);
      expect(f.tuning.current.hasTaste, isTrue);
    },
  );
  test('a hearing check runs to its end and can be switched off', () async {
    final c = f.commands;
    expect(
      await c.answerHearingCheck(commandId: '0', heard: true),
      isA<Rejected>(),
    );
    f.hearingBeeps = 3;
    f.hearingVolumeStep = true;
    await c.startHearingCheck(commandId: '1');
    await c.answerHearingCheck(commandId: '1v', heard: false);
    expect(f.hearing.current.settingVolume, isTrue);
    await c.answerHearingCheck(commandId: '1w', heard: true);
    expect(f.hearing.current.settingVolume, isFalse);
    f.interruptTest();
    expect(f.testInterrupted.current, isTrue);
    await c.replayHearingBeep(commandId: '1i');
    expect(f.testInterrupted.current, isFalse);
    f.changeHearingVolume();
    expect(f.hearing.current.volumeChanged, isTrue);
    await c.answerHearingCheck(commandId: '1x', heard: true);
    await c.answerHearingCheck(commandId: '1a', heard: false);
    expect(f.hearing.current.step, 0);
    expect(f.hearing.current.beep, 2);
    expect(f.hearing.current.progress, greaterThan(0));
    while (f.hearing.current.step != null) {
      await c.answerHearingCheck(commandId: '2', heard: true);
    }
    expect(f.hearing.current.saved, isTrue);
    expect(f.hearing.current.enabled, isTrue);
    await c.setHearingHelp(commandId: '3', on: false);
    expect(f.hearing.current.enabled, isFalse);
    await c.removeHearingCheck(commandId: '4');
    expect(f.hearing.current.saved, isFalse);
    await c.setTuningSpeaker(commandId: '5', speaker: true);
    expect(await c.startHearingCheck(commandId: '6'), isA<Rejected>());
  });
  test('a loudness warning stays until dismissed', () async {
    f.warnLoudness(LoudnessWarning.tooLoud);
    expect(f.loudness.current.warning, LoudnessWarning.tooLoud);
    await f.commands.dismissLoudnessWarning(commandId: '1');
    expect(f.loudness.current.warning, isNull);
    await f.commands.setLoudnessWarnings(
      commandId: '2',
      on: true,
      limitDb: 200,
    );
    expect(f.loudness.current.limitDb, 100);
  });
  test('the taste setup saves picks and can be skipped or finished', () async {
    expect(f.taste.current.status, TasteStatus.done);
    f.startTasteSetup();
    await f.commands.skipTasteSetup(commandId: '1');
    expect(f.taste.current.status, TasteStatus.skipped);
    await f.commands.setTasteLanguages(commandId: '2', codes: ['ml']);
    expect(f.taste.current.languages.where((l) => l.picked).single.code, 'ml');
    await f.commands.loadTasteArtists(commandId: '3');
    final a = f.taste.current.artists.first;
    await f.commands.setTasteArtist(
      commandId: '4',
      artistId: a.artistId,
      on: true,
    );
    expect(f.taste.current.artists.first.picked, isTrue);
    expect(f.taste.current.pickedArtists.single.artistId, a.artistId);
    await f.commands.finishTasteSetup(commandId: '5');
    expect(f.taste.current.status, TasteStatus.done);
    f.tasteError = ErrorCode.offline;
    expect(await f.commands.loadTasteArtists(commandId: '6'), isA<Rejected>());
    expect(f.taste.current.error, ErrorCode.offline);
  });
  test('data saver follows the connection when asked to', () async {
    final f = FakeAppApi();
    f.setOnMobileData(true);
    expect(f.dataSaver.current.active, isFalse);
    await f.commands.setDataSaver(
      commandId: '1',
      mode: DataSaverMode.mobileData,
    );
    expect(f.dataSaver.current.active, isTrue);
    f.setOnMobileData(false);
    expect(f.dataSaver.current.active, isFalse);
  });

  test('a moment plays, follows picks, and gives the queue back', () async {
    List<String> queue() => [
      for (final e in f.queue.current.entries) e.track.trackId,
    ];
    final before = queue();
    final c = f.commands;
    await c.previewMoment(commandId: '1', text: 'chill rap');
    expect(f.moment.current.preview, ['Chill']);
    expect(f.moment.current.status, MomentStatus.off);
    expect(await c.startMoment(commandId: '2', text: ''), isA<Rejected>());

    await c.startMoment(commandId: '3', text: 'Indian celebration');
    expect(f.moment.current.status, MomentStatus.on);
    expect(f.moment.current.understood, ['Indian', 'Celebration']);
    f.momentError = ErrorCode.offline;
    expect(await c.startMoment(commandId: '4', text: 'sleep'), isA<Rejected>());
    expect(f.moment.current.text, 'Indian celebration');
    expect(f.moment.current.error, ErrorCode.offline);
    f.momentError = null;

    final pick = f.home.current.first.items.first.id;
    await c.startMomentFromSongs(commandId: '5', trackIds: [pick]);
    expect(f.moment.current.picks.single.trackId, pick);
    expect(queue().first, pick);
    await c.stopMoment(commandId: '6');
    expect(f.moment.current.status, MomentStatus.off);
    expect(queue().skip(1), before);
  });
  test('a queue song can stop, loop and take songs after it', () async {
    final c = f.commands;
    QueueView q() => f.queue.current;
    final second = q().entries[1].entryId;
    await c.insertAfter(
      commandId: '1',
      expectedRevision: q().revision,
      entryId: second,
      trackIds: ['t8', 't9'],
    );
    expect(q().entries[2].track.trackId, 't8');
    expect(q().entries[3].track.trackId, 't9');
    await c.addCollectionToQueue(
      commandId: '2',
      kind: 'playlist',
      id: 'slow',
      afterEntryId: second,
    );
    expect(q().entries[2].track.trackId, 't0');
    final rows = q().entries.length;

    const kind = QueuePointKind.loopTo;
    await c.setQueuePoint(
      commandId: '3',
      expectedRevision: q().revision,
      point: (entryId: second, kind: kind),
    );
    await c.next(commandId: '4');
    await c.next(commandId: '5');
    expect(q().currentIndex, 0);
    expect(q().entries.length, rows);
    await c.remove(
      commandId: '6',
      expectedRevision: q().revision,
      entryId: second,
    );
    expect(q().point, isNull);
  });
  test('playlists are edited, linked, deleted and brought back', () async {
    final c = f.commands;
    final id = (await c.createPlaylist(
      commandId: '1',
      name: 'Mine',
    ) as Ack).createdId!;
    Playlist list() =>
        f.library.current.playlists.firstWhere((p) => p.playlistId == id);
    await c.addToPlaylist(
      commandId: '2',
      id: id,
      trackIds: ['t1', 't2'],
      expectedRevision: 0,
    );
    await c.movePlaylistEntry(
      commandId: '3',
      id: id,
      entryId: list().entries.last.entryId,
      toIndex: 0,
      expectedRevision: 1,
    );
    expect([for (final e in list().entries) e.track.trackId], ['t2', 't1']);
    expect(f.playlist(id).current, list());
    final stale = await c.renamePlaylist(
      commandId: '4',
      id: id,
      name: 'x',
      expectedRevision: 0,
    );
    expect((stale as Rejected).reason, ErrorCode.stale_revision);

    await c.linkPlaylist(commandId: '5', playlistId: id);
    await c.linkPlaylist(commandId: '6', playlistId: 'slow');
    var links = f.queue.current.linkedPlaylists;
    await c.moveLinkedPlaylist(
      commandId: '7',
      expectedRevision: f.queue.current.revision,
      linkId: links.last.linkId,
      toIndex: 0,
    );
    await c.unlinkPlaylist(
      commandId: '8',
      expectedRevision: f.queue.current.revision,
      linkId: links.first.linkId,
    );
    links = f.queue.current.linkedPlaylists;
    expect(links.single.title, 'Slow mornings');

    await c.deletePlaylist(commandId: '9', id: id, expectedRevision: 2);
    expect(f.library.current.playlists.length, 2);
    final notice = f.notices.current.single;
    expect(notice.kind, 'undo');
    await c.undo(commandId: '10', noticeId: notice.noticeId);
    expect(list().title, 'Mine');
    expect(f.notices.current, isEmpty);
  });
  test('songs of the queue are moved, grouped, put back and undone', () async {
    final c = f.commands;
    await c.clearQueue(
      commandId: '0',
      expectedRevision: f.queue.current.revision,
    );
    await c.addToQueue(
      commandId: '1',
      expectedRevision: f.queue.current.revision,
      trackIds: ['t1', 't2', 't3', 't4', 't5'],
    );
    final names = {
      for (final (i, e) in f.queue.current.entries.indexed) e.entryId: '$i',
    };
    final ids = names.keys.toList();
    String show() =>
        [for (final e in f.queue.current.entries) names[e.entryId] ?? 'x']
            .join();
    String groups() => f.queue.current.groups
        .map((g) => g.entryIds.map((e) => names[e] ?? 'x').join())
        .join(' ');
    int rev() => f.queue.current.revision;
    List<String> pick(String s) => [
      for (final i in s.split('')) ids[int.parse(i)],
    ];
    const start = '012345';
    expect(show(), start);
    Future<Reply> move(String s, int to) => c.moveEntries(
      commandId: 'm',
      expectedRevision: rev(),
      entryIds: pick(s),
      toIndex: to,
    );
    Future<Reply> undo() =>
        c.undoQueueEdit(commandId: 'u', expectedRevision: rev());

    await move('41', 2);
    expect(show(), '024135');
    await undo();
    expect(show(), start);
    expect((await undo() as Rejected).reason, ErrorCode.not_found);

    final made = await c.groupEntries(
      commandId: 'g',
      expectedRevision: rev(),
      entryIds: pick('42'),
    );
    final group = (made as Ack).createdId!;
    expect((show(), groups()), ('013425', '42'));
    await c.insertAfter(
      commandId: 'i',
      expectedRevision: rev(),
      entryId: ids[4],
      trackIds: ['t1'],
    );
    expect(groups(), '4x2');
    await move('1', 3);
    expect(groups(), '41x2');
    await move('1', 0);
    expect(groups(), '4x2');
    await undo();
    expect((show(), groups()), ('0341x25', '41x2'));
    await c.renameGroup(
      commandId: 'n',
      expectedRevision: rev(),
      groupId: group,
      name: ' Trip ',
    );
    expect(f.queue.current.groups.single.name, 'Trip');
    await c.setQueuePoint(
      commandId: 'l',
      expectedRevision: rev(),
      point: (entryId: ids[4], kind: QueuePointKind.loopGroup),
    );
    expect(f.queue.current.point?.entryId, ids[2]);
    await c.shuffleEntries(
      commandId: 's',
      expectedRevision: rev(),
      entryIds: f.queue.current.groups.single.entryIds,
    );
    expect((show(), groups()), ('032x145', '2x14'));
    expect(f.queue.current.point?.entryId, ids[4]);
    await undo();
    expect((show(), groups()), ('0341x25', '41x2'));
    await c.ungroup(commandId: 'x', expectedRevision: rev(), groupId: group);
    expect(f.queue.current.point, isNull);
    expect((show(), groups()), ('03412x5', ''));
    await c.removeEntries(
      commandId: 'r',
      expectedRevision: rev(),
      entryIds: pick('23'),
    );
    expect(show(), '041x5');

    final list = await c.createPlaylist(
      commandId: 'p',
      name: 'Picked',
      trackIds: ['t3', 't1', 't2'],
    ) as Ack;
    Playlist open() => f.library.current.playlists.firstWhere(
      (p) => p.playlistId == list.createdId,
    );
    await c.movePlaylistEntries(
      commandId: 'q',
      id: list.createdId!,
      entryIds: [open().entries[2].entryId, open().entries[0].entryId],
      toIndex: 1,
      expectedRevision: 0,
    );
    String songs() => open().entries.map((e) => e.track.trackId).join();
    String at(int i) => open().entries[i].entryId;
    final id = list.createdId!;
    int r() => open().revision;
    expect(songs(), 't1t2t3');
    final duo = await c.groupPlaylistEntries(
      commandId: 'r',
      id: id,
      entryIds: [at(2), at(0)],
      expectedRevision: r(),
    );
    expect((duo as Ack).createdId, open().groups.single.groupId);
    expect(songs(), 't2t3t1');
    await c.renamePlaylistGroup(
      commandId: 's',
      id: id,
      groupId: open().groups.single.groupId,
      name: 'Duo',
      expectedRevision: r(),
    );
    await c.removeFromPlaylist(
      commandId: 't',
      id: id,
      entryIds: [at(1)],
      expectedRevision: r(),
    );
    expect(open().groups, isEmpty);
    await c.undoPlaylistEdit(commandId: 'u', id: id, expectedRevision: r());
    expect((songs(), open().groups.single.name), ('t2t3t1', 'Duo'));
    await c.playCollection(
      commandId: 'v',
      kind: 'playlist',
      id: id,
      startIndex: 0,
      shuffle: false,
    );
    expect(f.queue.current.groups.single.name, 'Duo');
    await c.addCollectionToQueue(commandId: 'w', kind: 'playlist', id: id);
    expect(f.queue.current.groups.length, 2);
    await c.ungroupPlaylistEntries(
      commandId: 'x',
      id: id,
      groupId: open().groups.single.groupId,
      expectedRevision: r(),
    );
    expect(songs(), 't1t2t3');
    await c.shufflePlaylistEntries(
      commandId: 'y',
      id: id,
      entryIds: [at(0), at(1)],
      expectedRevision: r(),
    );
    expect(songs(), 't2t1t3');
  });

  test('a dislike in a moment is gone after it, and the like stays', () async {
    final f = FakeAppApi();
    final id = f.queue.current.entries.first.track.trackId;
    await f.commands.like(commandId: '1', trackId: id);
    await f.commands.startMoment(commandId: '2', text: 'party');
    await f.commands.dislike(commandId: '3', trackId: id);
    expect(f.dislikedTracks.current, {id});
    await f.commands.stopMoment(commandId: '4');
    expect(f.dislikedTracks.current, isEmpty);
  });

  test(
    'every page shows a like and the blocks list a song not queued',
    () async {
      final f = FakeAppApi();
      final t = f.album(samples.first.album.albumId!).current!.tracks.first;
      final album = f.album(t.album.albumId!);
      final artist = f.artist(t.artists.first.artistId);
      await f.commands.like(commandId: '1', trackId: t.trackId);
      bool liked(Iterable<TrackView> l) =>
          l.firstWhere((x) => x.trackId == t.trackId).liked;
      expect(liked(album.current!.tracks), isTrue);
      expect(liked(artist.current!.topTracks), isTrue);
      expect(
        liked(
          f.home.current.expand((s) => s.items).map((i) => i.track).nonNulls,
        ),
        isTrue,
      );
      List<String> blocked() => [
        for (final b in (f.blocks.current as Supported).value as List)
          b.target as String,
      ];
      expect(blocked(), isEmpty);
      await f.commands.blockTrack(commandId: '2', trackId: t.trackId);
      expect(blocked(), [t.trackId]);
      final banned = f.bannedSongs.current.single;
      expect(banned.track.title, t.title);
      expect(banned.blockId, 'block-${t.trackId}');
      final rows = f.home.current.where((s) => s.shelfId != 'me:liked');
      expect(
        rows.expand((s) => s.items).any((i) => i.track?.trackId == t.trackId),
        isFalse,
      );
      await f.commands.unblock(commandId: '3', blockId: 'block-${t.trackId}');
      expect(blocked(), isEmpty);
      expect(f.bannedSongs.current, isEmpty);
    },
  );

  test('a disliked song loses its like and leaves the suggestions', () async {
    final radio = f.queue.current.entries.last;
    expect(radio.origin, Origin.radio);
    final id = radio.track.trackId;
    await f.commands.like(commandId: '1', trackId: id);
    await f.commands.dislike(commandId: '2', trackId: id);
    expect(f.dislikedTracks.current, {id});
    expect(f.library.current.likedSongs.any((t) => t.trackId == id), isFalse);
    expect(f.queue.current.entries.any((e) => e.track.trackId == id), isFalse);
    await f.commands.like(commandId: '3', trackId: id);
    expect(f.dislikedTracks.current, isEmpty);
  });

  test(
    'moments follow chosen songs from albums and shelves and preserve likes',
    () async {
      final c = f.commands;
      final shelf = f.home.current.firstWhere(
        (s) => s.items.any((i) => i.track != null),
      );
      await c.startMomentFromSongs(commandId: 'a', trackIds: []);
      for (final (kind, id) in [
        ('album', samples.first.album.albumId!),
        ('homeShelf', shelf.shelfId),
      ]) {
        final r = await c.playCollection(
          commandId: kind,
          kind: kind,
          id: id,
          startIndex: 0,
          shuffle: false,
        );
        expect(r, isA<Ack>());
        expect(f.queue.current.entries.skip(1), isNotEmpty);
        expect(
          f.queue.current.entries
              .skip(1)
              .every((e) => e.origin == Origin.radio),
          isTrue,
        );
        expect(
          f.moment.current.picks.last.trackId,
          f.playback.current.track!.trackId,
        );
      }
      await c.addToQueue(
        commandId: 'add',
        expectedRevision: f.queue.current.revision,
        trackIds: samples.take(6).map((t) => t.trackId).toList(),
      );
      expect(
        f.moment.current.picks.map((t) => t.trackId),
        samples.skip(1).take(5).map((t) => t.trackId),
      );
      final song = samples.firstWhere((t) => !t.liked);
      await c.like(commandId: 'like', trackId: song.trackId);
      await c.stopMoment(commandId: 'stop');
      expect(
        f.library.current.likedSongs.any((t) => t.trackId == song.trackId),
        isTrue,
      );
    },
  );
}
