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
}
