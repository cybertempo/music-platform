import 'dart:async';

import 'package:app_api/app_api.dart';
import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:ui/ui.dart';

void main() {
  late FakeAppApi f;
  setUp(() => f = FakeAppApi());
  tearDown(() => f.dispose());
  Future<void> mount(
    WidgetTester t, {
    Slot slot = Slot.home,
    Size size = const Size(360, 640),
  }) async {
    t.view.devicePixelRatio = 1;
    t.view.physicalSize = size;
    addTearDown(t.view.reset);
    await t.pumpWidget(
      MaterialApp(
        theme: skin(Brightness.dark),
        home: Scaffold(body: Luma(f, (_) => const SizedBox()).block(slot)),
      ),
    );
    await t.pumpAndSettle();
  }

  Future<void> tap(WidgetTester t, String s) async {
    final target = find.text(s).last;
    if (find.text(s).evaluate().isEmpty) {
      await t.scrollUntilVisible(
        find.text(s),
        140,
        scrollable: find
            .descendant(
              of: find.byType(BottomSheet),
              matching: find.byType(Scrollable),
            )
            .first,
      );
    }
    if (target.hitTestable().evaluate().isEmpty) await t.ensureVisible(target);
    await t.pumpAndSettle();
    await t.tap(target);
    await t.pump(const Duration(milliseconds: 500));
    if (f.playback.current.status == Status.playing)
      await f.commands.pause(commandId: 'pause');
    await t.pumpAndSettle();
  }

  Future<Completer<Reply>> hold(WidgetTester t, {bool active = false}) async {
    if (active) f.showLooseMoment('earlier music');
    await mount(t);
    await tap(t, 'Moment mode');
    final field = find.byType(TextField);
    await t.ensureVisible(field);
    await t.enterText(field, 'quiet evening');
    await t.pumpAndSettle();
    final gate = Completer<Reply>();
    f.momentGate = gate;
    await tap(t, 'Play');
    expect(f.moment.current.status, MomentStatus.starting);
    return gate;
  }

  testWidgets('late rejection reaches app and reopened sheet', (t) async {
    final gate = await hold(t);
    await t.binding.handlePopRoute();
    await t.pumpAndSettle();
    expect(find.byType(BottomSheet), findsNothing);
    gate.complete(const Rejected(ErrorCode.not_found));
    await t.pumpAndSettle();
    const reason = 'No songs found for this moment.';
    expect(
      find.descendant(of: find.byType(SnackBar), matching: find.text(reason)),
      findsOneWidget,
    );
    await t.pump(const Duration(seconds: 5));
    await t.pumpAndSettle();
    await tap(t, 'Moment mode');
    expect(
      find.descendant(
        of: find.byType(BottomSheet),
        matching: find.text(reason),
      ),
      findsOneWidget,
    );
  });
  for (final active in [false, true]) {
    testWidgets('sheet cancellation with prior mode $active', (t) async {
      await hold(t, active: active);
      await tap(t, 'Cancel');
      expect(f.moment.current.status, MomentStatus.off);
      expect(
        find.text('Back to your music'),
        active ? findsOneWidget : findsNothing,
      );
      if (!active) {
        expect(find.byType(BottomSheet), findsOneWidget);
        expect(
          t.widget<TextField>(find.byType(TextField)).controller!.text,
          'quiet evening',
        );
      }
    });
    testWidgets('Home cancellation after dismiss with prior mode $active', (
      t,
    ) async {
      await hold(t, active: active);
      await t.binding.handlePopRoute();
      await t.pumpAndSettle();
      await t.tap(find.byTooltip('Cancel Moment mode'));
      await t.pumpAndSettle();
      expect(
        find.text('Back to your music'),
        active ? findsOneWidget : findsNothing,
      );
    });
    testWidgets('output is centered with mode active=$active', (t) async {
      if (active) f.showLooseMoment('quiet evening');
      await mount(t, slot: Slot.player, size: const Size(384, 845));
      expect(t.getCenter(find.text('Playing on')).dx, closeTo(192, 0.1));
      if (active) {
        expect(
          t.getCenter(find.byTooltip('Stop Moment mode · quiet evening')).dx,
          closeTo(192, 0.1),
        );
        expect(
          t.getTopLeft(find.text('Moment mode')).dy,
          greaterThan(t.getBottomLeft(find.text('Playing on')).dy),
        );
      }
    });
  }
  for (final slot in [Slot.mini, Slot.player]) {
    testWidgets('cancel first start silently from $slot', (t) async {
      f.showMomentStatus(MomentStatus.starting);
      await mount(t, slot: slot);
      await t.tap(find.byTooltip('Cancel Moment mode · Starting…'));
      await t.pumpAndSettle();
      expect(f.moment.current.status, MomentStatus.off);
      expect(find.byType(SnackBar), findsNothing);
    });
  }
  testWidgets('current song can seed a moment without restarting playback', (
    t,
  ) async {
    await mount(t);
    await tap(t, 'Moment mode');
    await f.commands.resume(commandId: 'resume');
    await t.pump();
    final before = f.playback.current;
    await t.scrollUntilVisible(
      find.text('Like this song'),
      120,
      scrollable: find
          .descendant(
            of: find.byType(BottomSheet),
            matching: find.byType(Scrollable),
          )
          .first,
    );
    await t.pumpAndSettle();
    await t.tap(find.text('Like this song'));
    await t.pumpAndSettle();
    expect(f.moment.current.picks.single.trackId, before.track!.trackId);
    expect(f.playback.current.entryId, before.entryId);
    expect(f.playback.current.status, Status.playing);
    await f.commands.pause(commandId: 'pause');
  });
  testWidgets(
    'preview, unavailable words, failure preserves query, retry and stop',
    (t) async {
      await mount(t);
      await tap(t, 'Moment mode');
      await t.enterText(find.byType(TextField), 'a');
      await t.pumpAndSettle();
      expect(
        find.text('Add a mood, a style, a language or an artist'),
        findsOneWidget,
      );
      await t.enterText(find.byType(TextField), 'quiet evening');
      await t.pumpAndSettle();
      expect(find.text('Evening'), findsOneWidget);
      f.momentError = ErrorCode.not_found;
      await tap(t, 'Play');
      expect(find.text('No songs found for this moment.'), findsOneWidget);
      expect(find.text('quiet evening'), findsOneWidget);
      f.momentError = ErrorCode.offline;
      await tap(t, 'Play');
      expect(find.text('Offline'), findsOneWidget);
      f.momentError = null;
      await tap(t, 'Play');
      expect(f.moment.current.text, 'quiet evening');
      await t.tap(find.byTooltip('Stop Moment mode'));
      await t.pumpAndSettle();
      expect(f.moment.current.status, MomentStatus.off);
      expect(find.text('Back to your music'), findsOneWidget);
    },
  );
  testWidgets('example starts immediately and cancelled starts are quiet', (
    t,
  ) async {
    await mount(t);
    await tap(t, 'Moment mode');
    f.momentError = ErrorCode.cancelled;
    await tap(t, 'celebration');
    expect(find.byType(SnackBar), findsNothing);
    f.momentError = null;
    await tap(t, 'Indian celebration');
    expect(f.moment.current.text, 'Indian celebration');
  });
  testWidgets('empty picks keep current song and explain what to do', (
    t,
  ) async {
    final before = f.playback.current;
    await mount(t);
    await tap(t, 'Moment mode');
    await tap(t, "I'll pick the first songs");
    expect(f.playback.current, before);
    expect(find.text('Play a song to set the moment'), findsWidgets);
    expect(f.moment.current.picks, isEmpty);
  });
  testWidgets('queue picker starts with selected songs', (t) async {
    await mount(t);
    await tap(t, 'Moment mode');
    await tap(t, 'Choose from queue');
    await tap(t, samples[0].title);
    await tap(t, samples[1].title);
    await tap(t, 'Start a moment');
    expect(
      f.moment.current.picks.map((s) => s.trackId),
      samples.take(2).map((s) => s.trackId),
    );
  });
  testWidgets('starting can be cancelled', (t) async {
    f.showMomentStatus(MomentStatus.starting);
    await mount(t, slot: Slot.moment);
    expect(find.text('Starting…'), findsOneWidget);
    await tap(t, 'Cancel');
    expect(f.moment.current.status, MomentStatus.off);
  });
  testWidgets('unavailable hides every entry and the sheet', (t) async {
    f.showMomentStatus(MomentStatus.unavailable);
    for (final s in [Slot.home, Slot.player, Slot.mini, Slot.moment]) {
      await mount(t, slot: s);
      expect(find.text('Moment mode'), findsNothing);
      expect(find.byTooltip('Moment mode'), findsNothing);
      expect(find.byType(TextField), findsNothing);
    }
  });
  for (final s in [Slot.player, Slot.mini]) {
    testWidgets('active $s can end a moment in one tap', (t) async {
      f.showLooseMoment('quiet afternoon');
      await mount(t, slot: s);
      await t.tap(find.byTooltip('Stop Moment mode · quiet afternoon'));
      await t.pumpAndSettle();
      expect(f.moment.current.status, MomentStatus.off);
    });
  }
}
