import 'dart:async';

import 'package:app_api/app_api.dart';
import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:ui/ui.dart';

void main() {
  late FakeAppApi f;
  late Luma l;
  setUp(() async {
    f = FakeAppApi();
    l = Luma(f, (_) => const SizedBox());
    await f.commands.selectOutput(commandId: 'output', outputId: 'bt');
  });
  tearDown(() => f.dispose());
  Future<void> show(WidgetTester t, {Slot slot = Slot.headphoneTuning}) async {
    t.view.devicePixelRatio = 1;
    t.view.physicalSize = const Size(390, 844);
    addTearDown(t.view.reset);
    await t.pumpWidget(
      MaterialApp(
        theme: skin(Brightness.dark),
        home: Scaffold(body: l.block(slot)),
      ),
    );
    await t.pumpAndSettle();
  }

  Future<void> tap(WidgetTester t, String name) async {
    final found = find.text(name);
    if (found.evaluate().isEmpty)
      await t.scrollUntilVisible(
        found,
        180,
        scrollable: find.byType(Scrollable).first,
      );
    await t.ensureVisible(found);
    await t.pumpAndSettle();
    await t.tap(found);
    await t.pumpAndSettle();
  }

  testWidgets(
    'guess is optional, search both lists and save for one output mode',
    (t) async {
      await show(t);
      expect(f.headphoneSearches, 1);
      expect(f.tuning.current.current, isNull);
      expect(find.text('Studio headphones'), findsOneWidget);
      expect(find.text('Is it one of these?'), findsOneWidget);
      await t.enterText(find.byType(TextField), 'pocket');
      await t.pumpAndSettle();
      await tap(t, 'Pocket Buds (ANC on)');
      await t.scrollUntilVisible(
        find.text('Very close match'),
        140,
        scrollable: find.byType(Scrollable).first,
      );
      expect(find.text('Very close match'), findsOneWidget);
      await t.scrollUntilVisible(
        find.textContaining('Less deep bass'),
        140,
        scrollable: find.byType(Scrollable).first,
      );
      expect(find.textContaining('Less deep bass'), findsOneWidget);
      await t.enterText(find.byType(TextField), 'Studio');
      await t.pumpAndSettle();
      await tap(t, 'Studio One');
      expect(f.tuning.current.current!.target, 'Studio One');
      await tap(t, 'Noise cancelling on');
      expect(f.tuning.current.current, isNull);
      await tap(t, 'Noise cancelling off');
      expect(f.tuning.current.current!.device, 'Pocket Buds (ANC on)');
      await tap(t, 'Remove tuning');
      expect(f.tuning.current.current, isNull);
    },
  );
  testWidgets('original releases on pointer up, cancel and leaving page', (
    t,
  ) async {
    await f.commands.applyTuning(commandId: 't', device: 'Studio One');
    await show(t);
    for (final end in ['up', 'cancel', 'leave']) {
      final g = await t.startGesture(t.getCenter(find.text('Original')));
      await t.pump();
      expect(f.tuning.current.comparing, isTrue);
      if (end == 'up') {
        await g.up();
      } else if (end == 'cancel') {
        await g.cancel();
      } else {
        await t.pumpWidget(const SizedBox());
        await g.up();
      }
      await t.pumpAndSettle();
      expect(f.tuning.current.comparing, isFalse);
    }
  });
  testWidgets(
    'speaker hides hearing check, changing output resets device selection',
    (t) async {
      await show(t);
      await tap(t, 'This is a speaker');
      expect(f.tuning.current.speaker, isTrue);
      expect(find.text('Hearing check'), findsNothing);
      await tap(t, 'This is a speaker');
      await tap(t, 'Studio One');
      await f.commands.selectOutput(commandId: 'switch', outputId: 'speaker');
      await t.pumpAndSettle();
      expect(find.text('This device'), findsOneWidget);
      expect(find.text('What should it sound like?'), findsNothing);
      expect(find.text('Noise cancelling'), findsNothing);
      expect(find.text('Hearing check'), findsNothing);
    },
  );
  testWidgets('unlisted form, playback gate, A/B and estimate', (t) async {
    await show(t);
    await tap(t, "Mine isn't listed");
    await tap(t, 'Earbud');
    expect(
      t
          .widget<FilledButton>(
            find.widgetWithText(FilledButton, 'Start listening test'),
          )
          .onPressed,
      isNull,
    );
    await f.commands.resume(commandId: 'music');
    await t.pumpAndSettle();
    await tap(t, 'Start listening test');
    await tap(t, 'B');
    expect(f.tuning.current.test!.side, TuningSide.b);
    await tap(t, 'No difference');
    await tap(t, 'Back');
    expect(f.tuning.current.test!.round, 0);
    final rounds = f.tuning.current.test!.rounds;
    for (var i = 0; i < rounds; i++) {
      await tap(t, 'B is better');
    }
    expect(find.text('Saved your tuning'), findsOneWidget);
    expect(find.text('Estimate'), findsOneWidget);
    await tap(t, 'Choose a sound');
    await t.scrollUntilVisible(
      find.text('Reference Open'),
      140,
      scrollable: find.byType(Scrollable).first,
    );
    expect(find.text('Reference Open'), findsOneWidget);
    expect(find.textContaining('match'), findsNothing);
    await tap(t, 'Reference Open');
    expect(f.tuning.current.current!.estimate, isTrue);
    await f.commands.pause(commandId: 'stop');
  });
  testWidgets('measured test ends on cancellation and original preference', (
    t,
  ) async {
    await f.commands.resume(commandId: 'music');
    await show(t);
    await tap(t, 'Studio One');
    await tap(t, 'Neutral');
    await tap(t, 'Tune it to my taste');
    await tap(t, 'Close');
    expect(f.tuning.current.test, isNull);
    await tap(t, 'Tune it to my taste');
    final n = f.tuning.current.test!.rounds;
    for (var i = 0; i < n; i++) {
      await f.commands.answerTuningTest(
        commandId: 'answer$i',
        answer: TuningAnswer.a,
      );
    }
    await t.pumpAndSettle();
    expect(find.textContaining('You preferred the original'), findsOneWidget);
    await f.commands.pause(commandId: 'stop');
  });
  testWidgets('hearing check, replay, cancel, completion and help', (t) async {
    await show(t);
    await tap(t, 'Start hearing check');
    expect(find.textContaining('Left ear'), findsOneWidget);
    await tap(t, 'Play again');
    await tap(t, 'No');
    expect(f.hearing.current.step, 1);
    await tap(t, 'Close');
    expect(f.hearing.current.step, isNull);
    await tap(t, 'Start hearing check');
    final steps = f.hearing.current.steps;
    for (var i = 0; i < steps; i++) {
      await tap(t, 'Yes');
    }
    expect(f.hearing.current.helps, isTrue);
    await tap(t, 'Hearing help');
    expect(f.hearing.current.enabled, isFalse);
    await tap(t, 'Remove hearing check');
    expect(f.hearing.current.saved, isFalse);
  });
  testWidgets('hearing problems and large differences use calm prompts', (
    t,
  ) async {
    await show(t);
    for (final problem in [...HearingProblem.values, null]) {
      f.publishHearing((
        saved: false,
        enabled: false,
        step: null,
        steps: 8,
        beep: 0,
        progress: 0,
        playing: false,
        settingVolume: false,
        volumeChanged: false,
        phoneVolume: null,
        rightEar: false,
        helps: problem == null ? false : null,
        largeDifference: problem == null,
        problem: problem,
      ));
      await t.pumpAndSettle();
      final message = switch (problem) {
        HearingProblem.tooLoud => 'Turn the volume down',
        HearingProblem.tooQuiet => 'Turn it up',
        HearingProblem.guessing => 'Some answers',
        null => 'audiologist',
      };
      await t.scrollUntilVisible(
        find.textContaining(message),
        120,
        scrollable: find.byType(Scrollable).first,
      );
      expect(find.textContaining(message), findsOneWidget);
    }
  });
  testWidgets('warnings remain until dismissed, and controls use dB', (
    t,
  ) async {
    await t.pumpWidget(MaterialApp(home: LumaShell(l)));
    await t.pumpAndSettle();
    for (final warning in LoudnessWarning.values) {
      f.warnLoudness(warning);
      await t.pumpAndSettle();
      await t.tap(find.byTooltip('Settings'));
      await t.pumpAndSettle();
      expect(
        find.textContaining(
          warning == LoudnessWarning.tooLoud ? 'too loud' : "week's worth",
        ),
        findsOneWidget,
      );
      await t.tap(find.byTooltip('Dismiss volume warning'));
      await t.pumpAndSettle();
      expect(f.loudness.current.warning, isNull);
      await t.tap(find.byTooltip('Back'));
      await t.pumpAndSettle();
    }
    await show(t, slot: Slot.loudness);
    expect(find.textContaining('92 dB (estimate)'), findsOneWidget);
    final slider = t.widget<Slider>(find.byType(Slider));
    expect(slider.min, 75);
    expect(slider.max, 100);
    expect(slider.value, 85);
    slider.onChanged!(90);
    slider.onChangeEnd!(90);
    await t.pumpAndSettle();
    expect(f.loudness.current.limitDb, 90);
    await tap(t, 'Loud-volume warning');
    expect(f.loudness.current.on, isFalse);
  });
  testWidgets('offline gives a source link and cancelled stays quiet', (
    t,
  ) async {
    f.headphoneSearchError = const Rejected(ErrorCode.offline);
    await show(t);
    expect(find.text('Source status'), findsOneWidget);
    await t.tap(find.text('Source status'));
    await t.pumpAndSettle();
    f.headphoneSearchError = const Rejected(ErrorCode.cancelled);
    await t.enterText(find.byType(TextField), 'Pocket');
    await t.pumpAndSettle();
    expect(find.byType(SnackBar), findsNothing);
  });

  testWidgets(
    'settings and equalizer both reach tuning, gated builds hide it',
    (t) async {
      t.view.devicePixelRatio = 1;
      t.view.physicalSize = const Size(390, 844);
      addTearDown(t.view.reset);
      await t.pumpWidget(MaterialApp(home: LumaShell(l)));
      await t.pumpAndSettle();
      await t.tap(find.byTooltip('Settings'));
      await t.pumpAndSettle();
      await tap(t, 'Headphone tuning');
      expect(find.text('Studio headphones'), findsOneWidget);
      await t.tap(find.byTooltip('Back'));
      await t.pumpAndSettle();
      await t.scrollUntilVisible(
        find.text('Equalizer'),
        -160,
        scrollable: find.byType(Scrollable).first,
      );
      await tap(t, 'Equalizer');
      expect(find.byType(Slider), findsNothing);
      await tap(t, 'Headphone tuning');
      expect(find.text('Studio headphones'), findsOneWidget);
      await tap(t, 'Studio One');
      expect(find.text('What should it sound like?'), findsOneWidget);
      await t.binding.handlePopRoute();
      await t.pumpAndSettle();
      expect(find.text('What are you using?'), findsOneWidget);
      await t.binding.handlePopRoute();
      await t.pumpAndSettle();
      expect(find.text('Equalizer'), findsOneWidget);
      l = Luma(f, (_) => const SizedBox(), capabilities: const {});
      await show(t, slot: Slot.settings);
      expect(find.text('Headphone tuning'), findsNothing);
      expect(find.text('Loud-volume warning'), findsNothing);
    },
  );
  testWidgets(
    'measured result is portable and mode switch restores its own profile',
    (t) async {
      await f.commands.applyTuning(commandId: 'device', device: 'Studio One');
      await f.commands.resume(commandId: 'play');
      await show(t);
      await tap(t, 'Tune it to my taste');
      final rounds = f.tuning.current.test!.rounds;
      for (var i = 0; i < rounds; i++) {
        await f.commands.answerTuningTest(
          commandId: 'a$i',
          answer: TuningAnswer.b,
        );
      }
      await t.pumpAndSettle();
      expect(find.textContaining('other measured headphones'), findsOneWidget);
      await tap(t, 'Choose a sound');
      await tap(t, 'My sound');
      expect(f.tuning.current.current!.mine, isTrue);
      await f.commands.pause(commandId: 'stop');
    },
  );

  for (final action in ['Neutral', 'Back', 'Pocket Buds (ANC off)']) {
    testWidgets('pending suggestions do not block $action', (t) async {
      final gate = Completer<Reply>();
      f.suggestionGate = gate;
      await show(t);
      await t.tap(find.text('Studio One'));
      await t.pump();
      await t.pump();
      expect(f.tuningChoices.current.loading, isTrue);
      if (action.startsWith('Pocket')) {
        await t.enterText(find.byType(TextField), 'ANC off');
        await t.pump();
        await t.pump();
      }
      await t.scrollUntilVisible(
        find.text(action),
        140,
        scrollable: find.byType(Scrollable).first,
      );
      await t.pump();
      await t.tap(find.text(action));
      await t.pump();
      await t.pump();
      expect(gate.isCompleted, isFalse);
      if (action == 'Back') {
        expect(find.text('What are you using?'), findsOneWidget);
      } else {
        expect(f.tuning.current.current!.device, 'Studio One');
        expect(
          f.tuning.current.current!.target,
          action == 'Neutral' ? isNull : action,
        );
      }
      gate.complete(const Rejected(ErrorCode.network));
      await t.pumpAndSettle();
      expect(find.byType(SnackBar), findsNothing);
      expect(find.text('Retry suggestions'), findsNothing);
    });
  }
  testWidgets('failed suggestion load offers an independent retry', (t) async {
    f.suggestionGate = Completer<Reply>()
      ..complete(const Rejected(ErrorCode.network));
    await show(t);
    await tap(t, 'Studio One');
    expect(find.text('Reference Open'), findsNothing);
    f.suggestionGate = null;
    await tap(t, 'Retry suggestions');
    await t.scrollUntilVisible(
      find.text('Reference Open'),
      140,
      scrollable: find.byType(Scrollable).first,
    );
    expect(find.text('Reference Open'), findsOneWidget);
    expect(f.suggestionRequests.length, 2);
  });
  testWidgets(
    'reopened estimate asks for form, reloads and supports repeating',
    (t) async {
      await f.commands.resume(commandId: 'play');
      await show(t);
      await tap(t, "Mine isn't listed");
      await tap(t, 'Earbud');
      await tap(t, 'Start listening test');
      final n = f.tuning.current.test!.rounds;
      for (var i = 0; i < n; i++) {
        await f.commands.answerTuningTest(
          commandId: 'q$i',
          answer: TuningAnswer.b,
        );
      }
      await t.pumpAndSettle();
      final original = f.tuning.current.current!;
      expect(original.estimate, isTrue);
      await t.pumpWidget(const SizedBox());
      await show(t);
      await tap(t, 'Choose a sound');
      expect(f.suggestionRequests, isEmpty);
      expect(find.text('Which type are you using?'), findsOneWidget);
      await tap(t, 'Over-ear');
      expect(f.suggestionRequests.single, (
        device: null,
        form: HeadphoneForm.overEar,
      ));
      await tap(t, 'Earbud');
      expect(f.suggestionRequests.last, (
        device: null,
        form: HeadphoneForm.earbud,
      ));
      await tap(t, 'Back');
      await tap(t, 'Repeat the listening test');
      expect(f.tuning.current.test, isNotNull);
      await tap(t, 'Close');
      expect(f.tuning.current.current, original);
      await f.commands.pause(commandId: 'stop');
    },
  );
}
