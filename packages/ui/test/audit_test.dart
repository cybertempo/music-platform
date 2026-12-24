import 'package:app_api/app_api.dart';
import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:ui/ui.dart';

void main() {
  late FakeAppApi f;
  late Luma l;
  setUp(() {
    f = FakeAppApi();
    l = Luma(f, (_) => const SizedBox(), capabilities: const {});
  });
  tearDown(() => f.dispose());
  Future<void> show(WidgetTester t, Widget w) async {
    await t.pumpWidget(
      MaterialApp(
        theme: skin(Brightness.dark),
        home: Scaffold(body: w),
      ),
    );
    await t.pumpAndSettle();
  }

  testWidgets('outage shows the deadline without polling', (t) async {
    f.setProviderOutage(
      SourceDownReason.blocked_by_provider,
      retryAfter: DateTime.now()
          .add(const Duration(hours: 1))
          .millisecondsSinceEpoch,
    );
    await show(t, l.block(Slot.sources));
    expect(find.textContaining('Next retry'), findsOneWidget);
    expect(find.textContaining('Navidrome'), findsOneWidget);
    final status = f.sources.current;
    await t.pump(const Duration(hours: 2));
    expect(f.sources.current, same(status));
  });
  testWidgets('EQ and volume send the contract units', (t) async {
    await show(t, l.block(Slot.eq));
    final band = t.widget<Slider>(find.byType(Slider).first);
    expect(band.divisions, 48);
    expect(band.semanticFormatterCallback!(-1.5), '-1.5 dB');
    band.onChanged!(-1.5);
    band.onChangeEnd!(-1.5);
    await t.pumpAndSettle();
    expect(f.eq.current.bandGains.first, -1.5);
    expect(find.text('-1.5'), findsOneWidget);
    await show(
      t,
      Builder(builder: (c) => l.parts.volume(c, l, f.playback.current)),
    );
    for (final v in [0.0, 1.0, 50.0, 100.0]) {
      final volume = t.widget<Slider>(find.byType(Slider));
      volume.onChanged!(v);
      volume.onChangeEnd!(v);
      await t.pump();
      expect(f.playback.current.volume, v.round());
    }
  });
  for (final kind in [
    SearchKind.albums,
    SearchKind.artists,
    SearchKind.playlists,
  ]) {
    testWidgets('opens the selected ${kind.name} result', (t) async {
      await f.commands.search(commandId: 'q', query: 'i', kind: kind);
      await t.pump(const Duration(milliseconds: 300));
      await show(t, l.block(Slot.search));
      final item = f.search.current.items.last;
      await t.tap(find.byKey(ValueKey((item.kind, item.id))));
      await t.pumpAndSettle();
      final expected = switch (item.kind) {
        MediaKind.album => f.album(item.id).current!.tracks.first,
        MediaKind.artist => f.artist(item.id).current!.topTracks.first,
        _ => f.playlist(item.id).current!.entries.first.track,
      };
      expect(find.text(expected.title), findsWidgets);
    });
  }
  testWidgets(
    'Load more preserves the selected category without duplicating rows',
    (t) async {
      await f.commands.search(
        commandId: 'p',
        query: 'i',
        kind: SearchKind.playlists,
      );
      await t.pump(const Duration(milliseconds: 300));
      await show(t, l.block(Slot.search));
      expect(find.text('Night drives'), findsOneWidget);
      await t.tap(find.text('Load more'));
      await t.pumpAndSettle();
      expect(find.text('2 playlists'), findsOneWidget);
      expect(find.text('Night drives'), findsOneWidget);
      expect(find.text('Slow mornings'), findsOneWidget);
      expect(find.text('Load more'), findsNothing);
    },
  );
  testWidgets('ready download has separate playback and extras controls', (
    t,
  ) async {
    await show(t, l.block(Slot.downloads));
    await t.tap(find.text('Offline Library'));
    await t.pumpAndSettle();
    expect(find.text('Retry missing'), findsNothing);
    await t.tap(find.byTooltip('Offline extras for മഴ'));
    await t.pumpAndSettle();
    expect(find.text('Audio · ready'), findsOneWidget);
    expect(f.playback.current.status, Status.paused);
    Navigator.of(t.element(find.text('Audio · ready'))).pop();
    await t.pumpAndSettle();
    await t.tap(find.byTooltip('Play பச்சை'));
    await t.pump();
    expect(f.playback.current.track!.trackId, 't1');
    await f.commands.pause(commandId: 'cleanup');
    await t.pump();
  });
  testWidgets('10k tracks build only viewport rows', (t) async {
    final large = FakeAppApi(catalogSize: 10000);
    addTearDown(large.dispose);
    int covers = 0;
    final shell = Luma(large, (_) {
      covers++;
      return const SizedBox();
    });
    expect(large.queue.current.entries.length, 10000);
    expect(large.downloads.current.tiles.last.total, 10000);
    for (final w in [
      shell.block(Slot.queue),
      playlistPane(shell, 'drive'),
      Builder(
        builder: (c) => downloadItems(
          c,
          shell,
          large.downloads.current.tiles.last,
          {'drive': 'Night drives'},
        ),
      ),
    ]) {
      covers = 0;
      await show(t, w);
      expect(covers, inInclusiveRange(1, 100));
    }
  });
}
