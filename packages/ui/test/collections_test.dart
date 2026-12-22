import 'dart:async';

import 'package:app_api/app_api.dart';
import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:ui/ui.dart';

class _Read<T> implements Read<T> {
  _Read(this.current);
  @override
  final T current;
  @override
  Stream<T> get changes => const Stream.empty();
}

class _Commands implements Commands {
  final open = Completer<Reply>();
  int opens = 0;
  String? rescanned;
  @override
  Future<Reply> openAlbum({
    required String commandId,
    required String albumId,
  }) {
    opens++;
    return open.future;
  }

  @override
  Future<Reply> rescanLocalFolder({
    required String commandId,
    required String folderId,
  }) async {
    rescanned = folderId;
    return const Ack();
  }

  @override
  dynamic noSuchMethod(Invocation i) => super.noSuchMethod(i);
}

class _TestApi extends FakeAppApi {
  @override
  final _Commands commands = _Commands();
  @override
  Read<List<LocalFolder>> get localFolders => _Read([
    (
      folderId: 'opaque-folder',
      displayLabel: 'Music',
      trackCount: 8,
      lastScan: null,
      scanning: false,
      progress: 0.0,
      errors: <String>[],
    ),
  ]);
  @override
  late final Read<Playback> playback = _Read<Playback>((
    status: Status.error,
    track: samples[2],
    entryId: 'local-entry',
    positionMs: 0,
    sampledAt: 0,
    durationMs: 100000,
    volume: 50,
    outputRouteName: 'Speaker',
    errorCode: ErrorCode.not_found,
  ));
}

void main() {
  Future<void> show(WidgetTester t, Widget child) async {
    await t.pumpWidget(
      MaterialApp(
        theme: skin(Brightness.dark),
        home: Scaffold(body: child),
      ),
    );
    await t.pumpAndSettle();
  }

  Luma shell(FakeAppApi api) => Luma(api, (_) => const SizedBox());
  testWidgets('artist opens nested album with artwork, year and duration', (
    t,
  ) async {
    final api = FakeAppApi();
    addTearDown(api.dispose);
    final l = shell(api);
    final id = samples.first.artists.first.artistId;
    final a = api.artist(id).current!;
    expect(a.appearsOn.single.kind, MediaKind.album);
    expect(a.relatedArtists.single.kind, MediaKind.artist);
    final item = a.albums.first;
    expect(item.artwork, isNotNull);
    await show(t, artistPane(l, id));
    await t.scrollUntilVisible(find.text(item.title), 180);
    await t.pumpAndSettle();
    await t.tap(find.text(item.title));
    await t.pumpAndSettle();
    expect(find.textContaining('Mira Vale · 2026 · 3:42'), findsOneWidget);
    expect(find.text('Shuffle'), findsOneWidget);
  });
  for (final kind in ['album', 'playlist']) {
    testWidgets(
      '$kind starts at the tapped row and supports play and shuffle',
      (t) async {
        final api = FakeAppApi();
        addTearDown(api.dispose);
        final l = shell(api);
        final albumId = api
            .artist(samples.first.artists.first.artistId)
            .current!
            .appearsOn
            .single
            .id;
        final album = api.album(albumId).current!;
        final tracks = kind == 'album'
            ? album.tracks
            : api
                  .playlist('drive')
                  .current!
                  .entries
                  .map((e) => e.track)
                  .toList();
        await show(
          t,
          kind == 'album' ? albumPane(l, albumId) : playlistPane(l, 'drive'),
        );
        await t.tap(find.text(tracks[1].title).first);
        await t.pump();
        expect(api.queue.current.currentIndex, 1);
        expect(api.queue.current.entries.length, tracks.length);
        expect(api.playback.current.track!.trackId, tracks[1].trackId);
        await t.tap(find.text('Play'));
        await t.pump();
        expect(api.queue.current.currentIndex, 0);
        await t.tap(find.text('Shuffle'));
        await t.pump();
        expect(api.queue.current.shuffle, Shuffle.tracks);
        await api.commands.pause(commandId: 'stop');
        await t.pump();
      },
    );
  }
  for (final reason in [
    ErrorCode.offline,
    ErrorCode.blocked_by_provider,
    ErrorCode.not_found,
  ]) {
    testWidgets('slow album opens once and explains $reason', (t) async {
      final api = _TestApi();
      addTearDown(api.dispose);
      final id = samples.first.artists.first.artistId;
      final item = api.artist(id).current!.albums.first;
      await show(t, artistPane(shell(api), id));
      await t.scrollUntilVisible(find.text(item.title), 180);
      await t.pumpAndSettle();
      await t.tap(find.text(item.title));
      await t.pump();
      await t.pump(const Duration(seconds: 5));
      expect(find.byType(CircularProgressIndicator), findsOneWidget);
      expect(api.commands.opens, 1);
      api.commands.open.complete(Rejected(reason));
      await t.pumpAndSettle();
      expect(find.text(explain(reason)), findsOneWidget);
      expect(find.byType(CircularProgressIndicator), findsNothing);
    });
  }
  testWidgets('missing local recording rescans the supplied folder ID', (
    t,
  ) async {
    final api = _TestApi();
    addTearDown(api.dispose);
    await show(t, shell(api).block(Slot.player));
    expect(find.text('This file was moved or deleted.'), findsOneWidget);
    await t.ensureVisible(find.text('Rescan'));
    await t.pumpAndSettle();
    await t.tap(find.text('Rescan'));
    await t.pump();
    expect(api.commands.rescanned, 'opaque-folder');
  });
}
