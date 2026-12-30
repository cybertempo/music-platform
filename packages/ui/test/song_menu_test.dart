import 'package:app_api/app_api.dart';
import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter/gestures.dart'
    show PointerDeviceKind, kSecondaryMouseButton;
import 'package:flutter/semantics.dart' show CustomSemanticsAction;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:ui/ui.dart';

void main() {
  late FakeAppApi f;
  late Luma l;
  const enabled = {
    UiCapability.queuePoints,
    UiCapability.linkedPlaylists,
    UiCapability.dislikes,
    UiCapability.createPlaylist,
  };
  setUp(() {
    f = FakeAppApi();
    l = Luma(f, (_) => const SizedBox(), capabilities: enabled);
  });
  tearDown(() => f.dispose());
  Future<void> mount(
    WidgetTester t,
    Widget w, {
    double width = 384,
    double height = 845,
    double scale = 1,
  }) async {
    t.view.devicePixelRatio = 1;
    t.view.physicalSize = Size(width, height);
    addTearDown(t.view.reset);
    await t.pumpWidget(
      MaterialApp(
        theme: skin(Brightness.dark),
        home: Scaffold(body: w),
        builder: (c, child) => MediaQuery(
          data: MediaQuery.of(c).copyWith(textScaler: TextScaler.linear(scale)),
          child: child!,
        ),
      ),
    );
    await t.pumpAndSettle();
  }

  Finder dots(int i) => find.byTooltip('More options for ${samples[i].title}');
  Future<void> tap(WidgetTester t, Finder target) async {
    await t.ensureVisible(target);
    await t.pumpAndSettle();
    await t.tap(target);
    await t.pumpAndSettle();
  }

  Future<void> choose(WidgetTester t, String label) =>
      tap(t, find.text(label).last);
  Future<void> search(WidgetTester t, String q) async {
    await t.enterText(find.byType(TextFormField), q);
    await t.pump(const Duration(milliseconds: 300));
    await t.pumpAndSettle();
  }

  Future<void> version(WidgetTester t) async {
    await mount(t, l.block(Slot.search));
    await search(t, 'Mazha');
    expect(dots(6), findsNWidgets(2));
    await tap(t, dots(6).last);
  }

  for (final label in [
    'Play next',
    'Add to queue',
    'Like',
    'Dislike',
    "Don't recommend",
    'Song details',
    'Add to playlist…',
  ]) {
    testWidgets('unplayed search version: $label', (t) async {
      final song = samples[6], before = f.playback.current;
      expect(
        f.queue.current.entries.any((e) => e.track.trackId == song.trackId),
        isFalse,
      );
      await version(t);
      await f.commands.pinEntry(
        commandId: 'revision',
        expectedRevision: 0,
        entryId: f.queue.current.entries.last.entryId,
        on: true,
      );
      await t.pump();
      await choose(t, label);
      switch (label) {
        case 'Play next':
          expect(f.queue.current.entries[1].track.trackId, song.trackId);
        case 'Add to queue':
          expect(
            f.queue.current.entries.any((e) => e.track.trackId == song.trackId),
            isTrue,
          );
        case 'Like':
          expect(f.library.current.likedSongs.last.trackId, song.trackId);
          await mount(t, l.block(Slot.library));
          await choose(t, 'Liked songs');
          await tap(t, dots(6).last);
          expect(find.text('Unlike'), findsOneWidget);
          await choose(t, 'Unlike');
          expect(
            f.library.current.likedSongs.any((x) => x.trackId == song.trackId),
            isFalse,
          );
        case 'Dislike':
          expect(f.dislikedTracks.current, contains(song.trackId));
          await tap(t, dots(6).last);
          await choose(t, 'Remove dislike');
          expect(f.dislikedTracks.current, isEmpty);
        case "Don't recommend":
          await tap(t, dots(6).last);
          await choose(t, 'Allow recommending');
          await tap(t, dots(6).last);
          expect(find.text("Don't recommend"), findsOneWidget);
        case 'Song details':
          expect(find.textContaining(song.album.title), findsWidgets);
        case 'Add to playlist…':
          await choose(t, 'New playlist');
          await t.enterText(find.byType(TextField).last, 'Cloud colours');
          await t.pump();
          await choose(t, 'Create');
          final created = f.library.current.playlists.last;
          expect(created.title, 'Cloud colours');
          expect(created.entries.single.track.trackId, song.trackId);
      }
      expect(f.playback.current, before);
    });
  }
  testWidgets('unavailable search version hides transport only', (t) async {
    await mount(t, l.block(Slot.search), width: 360, scale: 2);
    await search(t, 'Paper Boats');
    await tap(t, dots(7));
    expect(find.text('Play next'), findsNothing);
    expect(find.text('Add to queue'), findsNothing);
    expect(find.text('Like'), findsOneWidget);
  });
  testWidgets('first add waits paused', (t) async {
    await f.commands.clearQueue(commandId: 'clear', expectedRevision: 0);
    await f.commands.remove(
      commandId: 'remove',
      expectedRevision: f.queue.current.revision,
      entryId: f.queue.current.entries.single.entryId,
    );
    expect(f.queue.current.entries, isEmpty);
    await version(t);
    await choose(t, 'Add to queue');
    expect(f.playback.current.status, Status.paused);
    expect(f.playback.current.track!.trackId, samples[6].trackId);
  });
  testWidgets(
    'dots on Home, album, artist, playlist, downloads and local songs',
    (t) async {
      final song = samples.first;
      final album = f
          .artist(song.artists.first.artistId)
          .current!
          .appearsOn
          .single
          .id;
      final ds = f.downloads.current.tiles.last;
      for (final w in [
        l.block(Slot.home),
        albumPane(l, album),
        artistPane(l, song.artists.first.artistId),
        playlistPane(l, 'drive'),
        Builder(builder: (c) => downloadItems(c, l, ds, const {})),
        l.block(Slot.localFiles),
      ]) {
        await mount(t, w);
        expect(
          find.byTooltip(RegExp('More options for ')),
          findsWidgets,
          reason: w.toString(),
        );
      }
    },
  );
  testWidgets('long press opens the menu without playing', (t) async {
    await mount(t, l.block(Slot.localFiles));
    await t.longPress(find.text(samples[2].title));
    await t.pumpAndSettle();
    expect(find.text('Play next'), findsOneWidget);
    expect(f.playback.current.track!.trackId, samples.first.trackId);
  });
  for (final kind in [QueuePointKind.stopAfter, QueuePointKind.loopTo]) {
    testWidgets('queue mark toggles and clears: $kind', (t) async {
      await mount(t, l.block(Slot.queue));
      await tap(t, dots(2));
      final stop = kind == QueuePointKind.stopAfter;
      await choose(t, stop ? 'Stop after this song' : 'Loop up to this song');
      expect(f.queue.current.point?.kind, kind);
      await tap(t, dots(2));
      expect(
        find.text(stop ? "Don't stop here" : 'Stop looping'),
        findsOneWidget,
      );
      await t.binding.handlePopRoute();
      await t.pumpAndSettle();
      await choose(t, stop ? 'Stops here' : 'Loops to here');
      expect(f.queue.current.point, isNull);
    });
  }
  testWidgets('earlier entries omit points', (t) async {
    await f.commands.next(commandId: 'next');
    await f.commands.pause(commandId: 'pause');
    await mount(
      t,
      Builder(builder: (c) => l.parts.queueRow(c, l, f.queue.current, 0)),
    );
    await tap(t, dots(0));
    expect(find.text('Stop after this song'), findsNothing);
    expect(find.text('Loop up to this song'), findsNothing);
  });
  testWidgets('insert liked song and whole playlist after current', (t) async {
    await mount(t, l.block(Slot.queue));
    await tap(t, dots(0));
    await choose(t, 'Add after this…');
    await choose(t, samples[1].title);
    await choose(t, 'Add selected (1)');
    expect(f.queue.current.entries.length, 7);
    await tap(t, dots(0));
    await choose(t, 'Add after this…');
    await choose(t, 'Slow mornings');
    expect(f.queue.current.entries.length, 10);
  });
  void moveUp(WidgetTester t, String title) {
    final handle = t
        .widgetList<Semantics>(find.byType(Semantics))
        .firstWhere((s) => s.properties.label == 'Move $title');
    handle.properties.customSemanticsActions![const CustomSemanticsAction(
      label: 'Move up',
    )]!();
  }

  testWidgets('link two, reorder and unlink', (t) async {
    await mount(t, l.block(Slot.queue));
    for (final name in ['Night drives', 'Slow mornings']) {
      await choose(t, 'Link a playlist');
      await choose(t, name);
    }
    await choose(t, 'Then: Slow mornings');
    moveUp(t, 'Slow mornings');
    await t.pumpAndSettle();
    expect(f.queue.current.linkedPlaylists.first.playlistId, 'slow');
    await tap(t, find.byTooltip('Unlink Slow mornings'));
    expect(f.queue.current.linkedPlaylists.single.playlistId, 'drive');
  });
  testWidgets('online playlist membership and editable copy are independent', (
    t,
  ) async {
    final online = f.makeList(
      'Rain colours',
      [samples[3]],
      editable: false,
      owner: 'Cloud',
    );
    f.insert(online);
    await mount(t, playlistPane(l, online.playlistId));
    expect(find.text('Delete playlist'), findsNothing);
    await choose(t, 'Remove from library');
    expect(f.library.current.playlists, isNot(contains(online)));
    await choose(t, 'Add to library');
    expect(f.library.current.playlists, contains(online));
    await choose(t, 'Make a copy I can edit');
    final copy = f.library.current.playlists.last;
    expect(copy.editable, isTrue);
    expect(copy.playlistId, isNot(online.playlistId));
    expect(copy.entries.single.track.trackId, samples[3].trackId);
    expect(f.library.current.playlists, contains(online));
  });
  testWidgets('edit playlist using published revisions', (t) async {
    await mount(t, playlistPane(l, 'slow'));
    moveUp(t, samples[1].title);
    await t.pumpAndSettle();
    expect(
      f.playlist('slow').current!.entries.first.track.trackId,
      samples[1].trackId,
    );
    await tap(t, find.byTooltip('Remove ${samples[1].title} from playlist'));
    await choose(t, 'Rename');
    await t.enterText(find.byType(TextField), 'Sky');
    await t.pump();
    await choose(t, 'Save');
    await choose(t, 'Description');
    await t.enterText(find.byType(TextField), 'After dusk');
    await t.pump();
    await choose(t, 'Save');
    final p = f.playlist('slow').current!;
    expect(p.entries.length, 2);
    expect(p.title, 'Sky');
    expect(p.description, 'After dusk');
  });
  testWidgets('Library playlist actions stay behind the dots', (t) async {
    await mount(t, l.block(Slot.library));
    expect(find.text('Play after the queue'), findsNothing);
    await tap(t, find.byTooltip('More options for Slow mornings'));
    expect(find.text('Add to queue'), findsOneWidget);
    await choose(t, 'Play after the queue');
    expect(f.queue.current.linkedPlaylists.single.playlistId, 'slow');
  });
  testWidgets('desktop secondary click anchors to each queue row', (t) async {
    await mount(
      t,
      Center(child: SizedBox(width: 720, child: l.block(Slot.queue))),
      width: 1280,
      height: 800,
    );
    for (final i in [0, 1, 2]) {
      final title = find.text(samples[i].title).first;
      final pointer = t.getCenter(title);
      await t.tap(
        title,
        kind: PointerDeviceKind.mouse,
        buttons: kSecondaryMouseButton,
      );
      await t.pumpAndSettle();
      expect(t.takeException(), isNull);
      expect(find.text('Song details'), findsOneWidget);
      final heading = t.getRect(find.text(samples[i].title).last);
      expect(find.text(samples[i].title), findsNWidgets(2));
      // Tall menus shift upward to fit the window. The clicked song must
      // still be alongside the menu, even when the heading moves.
      final bottom = t.getRect(find.text('Remove from queue'));
      expect(
        pointer.dy,
        inInclusiveRange(heading.top - 32, bottom.bottom + 32),
      );
      expect((heading.left - pointer.dx).abs(), lessThan(160));
      await t.binding.handlePopRoute();
      await t.pumpAndSettle();
    }
  });
  testWidgets('tabs and Undo stay above the gesture inset', (t) async {
    t.view.padding = const FakeViewPadding(bottom: 24);
    t.view.viewPadding = const FakeViewPadding(bottom: 24);
    await mount(t, LumaShell(l));
    final tabBar = find
        .ancestor(
          of: find.byTooltip('Library'),
          matching: find.byWidgetPredicate(
            (w) => w is SizedBox && w.height == 64,
          ),
        )
        .first;
    expect(t.getBottomLeft(tabBar).dy, 821);
    await f.commands.deletePlaylist(
      commandId: 'delete',
      id: 'slow',
      expectedRevision: f.playlist('slow').current!.revision,
    );
    await t.pumpAndSettle();
    final undo = find.widgetWithText(TextButton, 'Undo');
    expect(t.getBottomLeft(undo).dy, lessThanOrEqualTo(821));
    expect(
      t.getBottomLeft(tabBar).dy,
      lessThanOrEqualTo(t.getTopLeft(undo).dy),
    );
    await tap(t, undo);
    expect(t.getBottomLeft(tabBar).dy, 821);
  });
  testWidgets('delete and undo in shell', (t) async {
    await mount(t, LumaShell(l));
    await tap(t, find.byTooltip('Library'));
    await choose(t, 'Slow mornings');
    await choose(t, 'Delete playlist');
    expect(f.library.current.playlists.length, 1);
    await choose(t, 'Undo');
    expect(f.library.current.playlists.length, 2);
  });
}
