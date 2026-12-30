import 'dart:async';

import 'package:app_api/app_api.dart';
import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter/semantics.dart' show CustomSemanticsAction;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:ui/ui.dart';

class _Record implements Commands {
  final moves = <(String, int, int)>[];
  final pending = Completer<Reply>();
  Commands? delayed;
  String? blocked;
  @override
  Future<Reply> move({
    required String commandId,
    required int expectedRevision,
    required String entryId,
    required int toIndex,
  }) {
    moves.add((entryId, toIndex, expectedRevision));
    if (delayed case final engine?) {
      Timer(
        const Duration(milliseconds: 20),
        () => engine.move(
          commandId: commandId,
          expectedRevision: expectedRevision,
          entryId: entryId,
          toIndex: toIndex,
        ),
      );
      return Future.value(const Ack());
    }
    return pending.future;
  }

  @override
  Future<Reply> blockTrack({
    required String commandId,
    required String trackId,
  }) async {
    blocked = trackId;
    return const Ack();
  }

  @override
  dynamic noSuchMethod(Invocation i) => super.noSuchMethod(i);
}

class _Api extends FakeAppApi {
  _Api({super.catalogSize});
  Commands get engine => super.commands;
  @override
  final _Record commands = _Record();
}

void main() {
  late _Api f;
  int covers = 0;
  Future<void> mount(
    WidgetTester t, {
    int count = 40,
    bool desktop = false,
  }) async {
    f = _Api(catalogSize: count);
    addTearDown(f.dispose);
    t.view.devicePixelRatio = 1;
    t.view.physicalSize = Size(desktop ? 1120 : 384, 845);
    addTearDown(t.view.reset);
    covers = 0;
    final l = Luma(f, (_) {
      covers++;
      return const SizedBox();
    });
    await t.pumpWidget(
      MaterialApp(
        theme: skin(Brightness.dark),
        home: Scaffold(body: l.block(Slot.queue)),
      ),
    );
    await t.pumpAndSettle();
  }

  Finder dot(int i) => find.byWidgetPredicate(
    (w) => w is Semantics && w.properties.label == 'Move ${samples[i].title}',
  );
  Future<TestGesture> drag(WidgetTester t, int start, int end) async {
    final a = t.getCenter(dot(start)), b = t.getCenter(dot(end));
    final g = await t.startGesture(a);
    await t.pump();
    await g.moveBy(const Offset(0, 1));
    await t.pump(const Duration(milliseconds: 300));
    for (var step = 1; step <= 16; step++) {
      await g.moveTo(Offset.lerp(a, b, step / 16)!);
      await t.pump(const Duration(milliseconds: 25));
    }
    await t.pump(const Duration(milliseconds: 300));
    return g;
  }

  for (final (a, b) in [(1, 3), (4, 1), (2, 5), (1, 1)]) {
    testWidgets('drag $a to $b, pending projection and rejection', (t) async {
      await mount(t);
      final old = t.getCenter(dot(a));
      final g = await drag(t, a, b == a ? 3 : b);
      if (a == b) {
        await g.moveTo(old);
        await t.pumpAndSettle();
      }
      await g.up();
      await t.pumpAndSettle();
      if (a == b) {
        expect(f.commands.moves, isEmpty);
        return;
      }
      expect(f.commands.moves, [(f.queue.current.entries[a].entryId, b, 0)]);
      expect(t.getCenter(dot(a)).dy, closeTo(old.dy + 72 * (b - a), 2));
      f.commands.pending.complete(const Rejected(ErrorCode.stale_revision));
      await t.pumpAndSettle();
      expect(t.getCenter(dot(a)), old);
    });
  }
  for (final i in [1, 2]) {
    testWidgets('advance while dragging $i', (t) async {
      await mount(t);
      final id = f.queue.current.entries[i].entryId;
      final g = await drag(t, i, 3);
      await f.engine.next(commandId: 'next');
      await t.pump();
      await g.up();
      await t.pump();
      await t.pump(const Duration(milliseconds: 500));
      if (i == 1) {
        expect(f.commands.moves, isEmpty);
      } else {
        expect(f.commands.moves, [(id, 3, f.queue.current.revision)]);
      }
    });
  }
  testWidgets(
    'Ack precedes the snapshot by 20ms without a single frame jumping back',
    (t) async {
      await mount(t);
      f.commands.delayed = f.engine;
      final target = t.getCenter(dot(3));
      final g = await drag(t, 1, 3);
      await g.up();
      for (var frame = 0; frame < 80 && f.commands.moves.isEmpty; frame++) {
        await t.pump(const Duration(milliseconds: 8));
      }
      expect(f.commands.moves, hasLength(1));
      expect(f.queue.current.revision, 0);
      for (var frame = 0; frame < 8; frame++) {
        await t.pump(const Duration(milliseconds: 5));
        expect(t.getCenter(dot(1)), target, reason: 'frame $frame');
      }
      expect(f.queue.current.revision, 1);
    },
  );
  testWidgets('Ack without snapshot unlocks after two seconds', (t) async {
    await mount(t);
    f.commands.pending.complete(const Ack());
    final old = t.getCenter(dot(1));
    final g = await drag(t, 1, 3);
    await g.up();
    await t.pumpAndSettle();
    expect(t.getCenter(dot(1)), isNot(old));
    await t.pump(const Duration(seconds: 2));
    await t.pumpAndSettle();
    expect(t.getCenter(dot(1)), old);
  });
  testWidgets('appended suggestions stay after the old last drop gap', (
    t,
  ) async {
    await mount(t);
    final g = await drag(t, 2, 5);
    await f.engine.addToQueue(
      commandId: 'suggestions',
      expectedRevision: 0,
      trackIds: [samples.last.trackId],
    );
    await t.pump();
    await g.up();
    await t.pumpAndSettle();
    expect(f.commands.moves.single, (f.queue.current.entries[2].entryId, 5, 1));
  });
  for (final removeBoth in [false, true]) {
    testWidgets('missing upper neighbour, both removed=$removeBoth', (t) async {
      await mount(t);
      final entries = f.queue.current.entries;
      final g = await drag(t, 1, 3);
      for (final i in [3, if (removeBoth) 4]) {
        await f.engine.remove(
          commandId: 'remove$i',
          expectedRevision: f.queue.current.revision,
          entryId: entries[i].entryId,
        );
      }
      await t.pump();
      await g.up();
      await t.pumpAndSettle();
      if (removeBoth) {
        expect(f.commands.moves, isEmpty);
      } else {
        expect(f.commands.moves.single, (entries[1].entryId, 2, 1));
      }
    });
  }
  testWidgets('500 songs stay lazy and scrolling a title does not move', (
    t,
  ) async {
    await mount(t, count: 500);
    expect(covers, inInclusiveRange(1, 50));
    final list = t.state<ScrollableState>(find.byType(Scrollable).first);
    await t.dragFrom(const Offset(190, 260), const Offset(0, -150));
    await t.pumpAndSettle();
    expect(list.position.pixels, greaterThan(0));
    expect(f.commands.moves, isEmpty);
  });
  testWidgets('move actions and latest revision', (t) async {
    await mount(t);
    final handle = t
        .widgetList<Semantics>(find.byType(Semantics))
        .firstWhere((s) => s.properties.label == 'Move ${samples[2].title}');
    for (final label in ['Move up', 'Move down']) {
      handle.properties.customSemanticsActions![CustomSemanticsAction(
        label: label,
      )]!();
    }
    expect(f.commands.moves.map((m) => m.$2), [1, 3]);
  });
  for (final i in [0, 1, 2, 3]) {
    testWidgets('menu for $i', (t) async {
      await mount(t, desktop: i == 3);
      await t.tap(find.byTooltip('More options for ${samples[i].title}'));
      await t.pumpAndSettle();
      expect(find.text('Play next'), i > 1 ? findsOneWidget : findsNothing);
      expect(find.text('Song details'), findsOneWidget);
      expect(find.text('Remove from queue'), findsOneWidget);
      if (i == 2) {
        await f.engine.pinEntry(
          commandId: 'pin',
          entryId: f.queue.current.entries[i].entryId,
          on: true,
          expectedRevision: 0,
        );
        await t.pump();
        await t.tap(find.text('Play next'));
        await t.pumpAndSettle();
        expect(f.commands.moves.single.$3, f.queue.current.revision);
      } else {
        await t.tap(find.text("Don't recommend"));
        await t.pumpAndSettle();
        expect(f.commands.blocked, samples[i].trackId);
        expect(find.text("Won't be suggested again"), findsOneWidget);
      }
    });
  }
}
