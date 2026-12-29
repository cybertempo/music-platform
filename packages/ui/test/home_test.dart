import 'dart:async';

import 'package:app_api/app_api.dart';
import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:ui/ui.dart';

class _Read<T> implements Read<T> {
  _Read(this.current);
  @override
  T current;
  final controller = StreamController<T>.broadcast();
  @override
  Stream<T> get changes => controller.stream;
  void emit(T value) {
    current = value;
    controller.add(value);
  }
}

class _Commands implements Commands {
  int loads = 0, refreshes = 0;
  String? played;
  int? from;
  @override
  Future<Reply> playCollection({
    required String commandId,
    required String kind,
    required String id,
    required int startIndex,
    required bool shuffle,
  }) async {
    expect(kind, 'homeShelf');
    expect(shuffle, isFalse);
    played = id;
    from = startIndex;
    return const Ack();
  }

  @override
  Future<Reply> loadHome({required String commandId}) async {
    loads++;
    return const Ack();
  }

  @override
  Future<Reply> refreshHome({required String commandId}) async {
    refreshes++;
    return const Ack();
  }

  @override
  Future<Reply> play({
    required String commandId,
    String? trackId,
    String? entryId,
  }) async {
    expect(entryId, isNull);
    played = trackId;
    return const Ack();
  }

  @override
  dynamic noSuchMethod(Invocation i) => super.noSuchMethod(i);
}

class _Api extends FakeAppApi {
  @override
  final _Commands commands = _Commands();
  @override
  late final _Read<List<Shelf>> home = _Read<List<Shelf>>(super.home.current);
  @override
  late final _Read<Playback> playback = _Read<Playback>(super.playback.current);
  @override
  void dispose() {
    home.controller.close();
    playback.controller.close();
    super.dispose();
  }
}

void main() {
  late _Api api;
  late Luma l;
  setUp(() {
    api = _Api();
    l = Luma(api, (_) => const SizedBox());
  });
  tearDown(() => api.dispose());
  Future<void> mount(WidgetTester t, Widget child) async {
    t.view.devicePixelRatio = 1;
    t.view.physicalSize = const Size(390, 844);
    addTearDown(t.view.reset);
    await t.pumpWidget(
      MaterialApp(
        theme: skin(Brightness.dark),
        home: Scaffold(body: child),
      ),
    );
    await t.pumpAndSettle();
  }

  testWidgets('mixed shelves count only songs before the tapped item', (
    t,
  ) async {
    final song = api.home.current.firstWhere(
      (s) => s.items.where((m) => m.track != null).length > 1,
    );
    final other = api.home.current
        .expand((s) => s.items)
        .firstWhere((m) => m.kind != MediaKind.track);
    final tracks = song.items.where((m) => m.track != null).toList();
    api.home.emit([
      (
        shelfId: 'mixed',
        kind: 'source',
        title: 'Mixed',
        items: [other, tracks.first, tracks[1]],
        loading: false,
        error: null,
      ),
    ]);
    await mount(t, l.block(Slot.home));
    await t.ensureVisible(find.text(tracks[1].title));
    await t.pumpAndSettle();
    await t.tap(find.text(tracks[1].title));
    await t.pumpAndSettle();
    expect(api.commands.played, 'mixed');
    expect(api.commands.from, 1);
  });
  testWidgets('Home loads once across tab changes and plays a source track', (
    t,
  ) async {
    final row = api.home.current.firstWhere((s) => s.kind == 'source');
    api.home.emit([row]);
    await mount(t, LumaShell(l));
    expect(api.commands.loads, 1);
    expect(find.text('Recently played'), findsNothing);
    await t.tap(find.text(row.items.first.title).first);
    expect(api.commands.played, row.shelfId);
    expect(api.commands.from, 0);
    for (final tab in ['Search', 'Home']) {
      await t.tap(find.byTooltip(tab));
      await t.pumpAndSettle();
    }
    expect(api.commands.loads, 1);
    await t.drag(find.byType(RefreshIndicator), const Offset(0, 420));
    await t.pumpAndSettle();
    expect(api.commands.refreshes, 1);
  });
  testWidgets(
    'Home retains rows while loading and explains offline empty rows',
    (t) async {
      final row = api.home.current.first;
      await mount(t, l.block(Slot.home));
      const failed = (
        shelfId: 'ytmusic:top-songs',
        kind: 'source',
        title: 'Top songs',
        items: <MediaItem>[],
        loading: false,
        error: ErrorCode.offline,
      );
      api.home.emit([
        (
          shelfId: row.shelfId,
          kind: row.kind,
          title: row.title,
          items: row.items,
          loading: true,
          error: null,
        ),
        failed,
      ]);
      await t.pump();
      await t.pump();
      expect(find.byType(LinearProgressIndicator), findsOneWidget);
      expect(find.text('Top songs · Offline'), findsOneWidget);
      expect(find.text(row.title), findsOneWidget);
      api.home.emit([failed]);
      await t.pumpAndSettle();
      expect(find.textContaining('Play something'), findsOneWidget);
    },
  );
  testWidgets('initial load shows shelves, idle player stays hidden', (
    t,
  ) async {
    api.home.emit([
      (
        shelfId: 'pending',
        kind: 'source',
        title: 'New',
        items: <MediaItem>[],
        loading: true,
        error: null,
      ),
    ]);
    final p = api.playback.current;
    api.playback.emit((
      status: Status.idle,
      entryId: null,
      track: null,
      positionMs: 0,
      sampledAt: 0,
      durationMs: 0,
      volume: p.volume,
      outputRouteName: p.outputRouteName,
      errorCode: null,
    ));
    await mount(t, LumaShell(l));
    expect(find.bySemanticsLabel('Loading Home'), findsOneWidget);
    expect(find.byTooltip('Next'), findsNothing);
    expect(find.text('Nothing playing'), findsNothing);
    t.view.physicalSize = const Size(1280, 844);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    await t.pumpAndSettle();
    expect(find.byTooltip('Refresh Home'), findsOneWidget);
  });
  testWidgets('empty search gives a hint and recent searches can be replayed', (
    t,
  ) async {
    final f = FakeAppApi();
    addTearDown(f.dispose);
    await mount(t, Luma(f, (_) => const SizedBox()).block(Slot.search));
    expect(find.textContaining('Search by song'), findsOneWidget);
    for (final q in ['Mazha', '']) {
      await t.enterText(find.byType(TextFormField), q);
      await t.pump(const Duration(milliseconds: 300));
      await t.pumpAndSettle();
    }
    // Simulate a slow provider completing the previous request after clear.
    await f.commands.search(commandId: 'late', query: 'zzzzzzz');
    await t.pump(const Duration(milliseconds: 300));
    await t.pumpAndSettle();
    expect(find.text('Recent searches'), findsOneWidget);
    expect(find.textContaining('No matches'), findsNothing);
    await t.tap(find.text('Mazha'));
    await t.pump(const Duration(milliseconds: 300));
    await t.pumpAndSettle();
    expect(f.search.current.query, 'Mazha');
    expect(
      t.widget<EditableText>(find.byType(EditableText)).controller.text,
      'Mazha',
    );
  });
  for (final slot in [Slot.player, Slot.mini]) {
    testWidgets(
      'Retry in $slot preserves all three entries and the second position',
      (t) async {
        final f = FakeAppApi();
        addTearDown(f.dispose);
        // The same recording occurs twice. Retrying by track ID would jump to the first entry.
        final list = f.makeList('Repeats', [
          samples[0],
          samples[0],
          samples[2],
        ]);
        f.insert(list);
        await f.commands.playCollection(
          commandId: 'start',
          kind: 'playlist',
          id: list.playlistId,
          startIndex: 1,
          shuffle: false,
        );
        final ids = f.queue.current.entries.map((e) => e.entryId).toList();
        expect(ids, hasLength(3));
        expect(f.playback.current.entryId, ids[1]);
        f.failPlayback(ErrorCode.network);
        await mount(t, Luma(f, (_) => const SizedBox()).block(slot));
        final retry = find.byTooltip('Retry');
        await t.ensureVisible(retry);
        await t.pumpAndSettle();
        await t.tap(retry);
        await t.pump(const Duration(milliseconds: 600));
        expect(
          f.queue.current.entries.map((e) => e.entryId),
          orderedEquals(ids),
        );
        expect(f.queue.current.currentIndex, 1);
        expect(f.playback.current.entryId, ids[1]);
        expect(f.playback.current.status, Status.playing);
        await f.commands.pause(commandId: 'stop');
      },
    );
  }
  testWidgets('keyboard search submits the current text', (t) async {
    final f = FakeAppApi();
    addTearDown(f.dispose);
    await mount(t, Luma(f, (_) => const SizedBox()).block(Slot.search));
    await t.showKeyboard(find.byType(TextFormField));
    final input = t.widget<EditableText>(find.byType(EditableText));
    expect(input.textInputAction, TextInputAction.search);
    input.controller.text = 'Mazha';
    await t.testTextInput.receiveAction(TextInputAction.search);
    await t.pump(const Duration(milliseconds: 300));
    expect(f.search.current.query, 'Mazha');
  });
  for (final code in [
    ErrorCode.network,
    ErrorCode.offline,
    ErrorCode.unavailable,
    ErrorCode.blocked_by_provider,
    ErrorCode.rate_limited,
    ErrorCode.internal,
  ]) {
    testWidgets('both players explain $code and retry the same song', (
      t,
    ) async {
      api.playback.emit((
        status: Status.error,
        track: samples[1],
        entryId: null,
        positionMs: 0,
        sampledAt: 0,
        durationMs: 150000,
        volume: 50,
        outputRouteName: 'Speaker',
        errorCode: code,
      ));
      for (final slot in [Slot.mini, Slot.player]) {
        api.commands.played = null;
        await mount(t, l.block(slot));
        expect(find.text(explain(code)), findsOneWidget);
        if (code == ErrorCode.blocked_by_provider)
          expect(find.textContaining('Try mobile data'), findsOneWidget);
        final button = find.byTooltip('Retry');
        await t.ensureVisible(button);
        await t.pumpAndSettle();
        await t.tap(button);
        expect(api.commands.played, samples[1].trackId);
      }
    });
  }
}
