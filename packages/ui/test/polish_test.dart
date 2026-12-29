import 'package:app_api/app_api.dart';
import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:ui/ui.dart';

class _Fixed<T> implements Read<T> {
  const _Fixed(this.current);
  @override
  final T current;
  @override
  Stream<T> get changes => const Stream.empty();
}

class _LongTitle extends FakeAppApi {
  _LongTitle({this.playing = false});
  final bool playing;
  @override
  late final Read<Playback> playback = _Fixed((
    status: playing ? Status.playing : Status.paused,
    entryId: 'test',
    positionMs: 85000,
    sampledAt: playing ? DateTime.now().millisecondsSinceEpoch : 0,
    durationMs: 224000,
    volume: 80,
    outputRouteName: 'This device',
    errorCode: null,
    track: (
      trackId: 'demo',
      title: 'Golden Coast (From "The Long Way Home")',
      romanizedTitle: null,
      artists: [
        for (final name in [
          'Arun Loam',
          'Mira Vale',
          'The Indigo Loft',
          'Nila Rue',
        ])
          (artistId: name, name: name, romanizedName: null),
      ],
      album: samples[1].album,
      artwork: samples[1].artwork,
      durationMs: 224000,
      sourceLabel: 'Radio',
      versionLabel: 'Studio',
      availability: Availability.available,
      reason: null,
      offlineState: null,
      liked: true,
      inListenLater: false,
    ),
  ));
}

void main() {
  setUpAll(() async {
    for (final f in [
      'Manrope',
      'NotoSansMalayalam',
      'NotoSansTamil',
      'NotoSansDevanagari',
    ]) {
      await (FontLoader(
        'packages/ui/$f',
      )..addFont(rootBundle.load('assets/$f.ttf'))).load();
    }
    await (FontLoader(
      'MaterialIcons',
    )..addFont(rootBundle.load('fonts/MaterialIcons-Regular.otf'))).load();
  });
  late FakeAppApi f;
  Future<void> mount(
    WidgetTester t, {
    Size size = const Size(384, 845),
    double scale = 1,
    bool long = false,
    bool playing = false,
    Parts parts = const Parts(),
    bool motion = true,
  }) async {
    f = long || playing ? _LongTitle(playing: playing) : FakeAppApi();
    addTearDown(f.dispose);
    t.view.devicePixelRatio = 1;
    t.view.physicalSize = size;
    addTearDown(t.view.reset);
    final l = Luma(
      f,
      (h) => long
          ? Image.asset('assets/cover1.jpg', fit: BoxFit.cover)
          : const SizedBox(),
      parts: parts,
    );
    await t.pumpWidget(
      MaterialApp(
        debugShowCheckedModeBanner: false,
        theme: skin(Brightness.dark),
        home: Builder(
          builder: (c) => MediaQuery(
            data: MediaQuery.of(c).copyWith(
              padding: const EdgeInsets.only(top: 42, bottom: 24),
              textScaler: TextScaler.linear(scale),
              disableAnimations: !motion,
            ),
            child: long
                ? Scaffold(body: SafeArea(child: l.block(Slot.player)))
                : LumaShell(l),
          ),
        ),
      ),
    );
    await t.pumpAndSettle(
      const Duration(milliseconds: 100),
      EnginePhase.sendSemanticsUpdate,
      const Duration(seconds: 5),
    );
  }

  Future<void> tap(WidgetTester t, Finder finder) async {
    await t.ensureVisible(finder);
    await t.pumpAndSettle();
    await t.tap(finder);
    await t.pumpAndSettle();
  }

  Future<void> back(WidgetTester t) async {
    await t.binding.handlePopRoute();
    await t.pumpAndSettle();
  }

  bool canPop(WidgetTester t) =>
      t.widget<PopScope<Object?>>(find.byType(PopScope<Object?>)).canPop;
  Future<void> appearance(WidgetTester t) async {
    await tap(t, find.byTooltip('Settings'));
    await t.scrollUntilVisible(
      find.text('Colour'),
      260,
      scrollable: find.byType(Scrollable).first,
    );
    await tap(t, find.text('Colour'));
  }

  Future<void> open(WidgetTester t) async {
    await t.drag(find.textContaining('Mazha').last, const Offset(0, -65));
    await t.pumpAndSettle();
    expect(find.byTooltip('More options'), findsOneWidget);
  }

  testWidgets('mini player respects replacement artwork and play button', (
    t,
  ) async {
    await mount(
      t,
      parts: Parts(
        artwork: (c, l, track, size) => const Text('art'),
        playButton: (c, l, p, {bool compact = false}) =>
            Text(compact ? 'compact' : 'full'),
      ),
    );
    expect(find.text('compact'), findsOneWidget);
    expect(find.text('art'), findsWidgets);
  });

  testWidgets('Home settles between compact progress ticks while playing', (
    t,
  ) async {
    await mount(t, playing: true);
    expect(find.byTooltip('Pause'), findsOneWidget);
    await t.pump(const Duration(seconds: 1));
    expect(t.binding.hasScheduledFrame, isFalse);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('song menu keeps text and icons inside the page margins', (
    t,
  ) async {
    await mount(t);
    await open(t);
    await tap(t, find.byTooltip('More options'));
    for (final type in [Icon, Text]) {
      final items = find.descendant(
        of: find.byType(BottomSheet),
        matching: find.byType(type),
      );
      expect(items, findsWidgets);
      for (final e in items.evaluate()) {
        final rect = t.getRect(find.byWidget(e.widget));
        expect(rect.left, greaterThanOrEqualTo(20));
        expect(rect.right, lessThanOrEqualTo(364));
      }
    }
    await expectLater(
      find.byType(Overlay).first,
      matchesGoldenFile('goldens/song-menu-phone-dark.png'),
    );
  }, tags: ['golden']);

  testWidgets('Settings end with crash reports', (t) async {
    await mount(t);
    f.setCrashes(['Closed unexpectedly']);
    await tap(t, find.byTooltip('Settings'));
    await t.drag(find.byType(ListView).first, const Offset(0, -1500));
    await t.pumpAndSettle();
    expect(find.text('Crash reports').hitTestable(), findsOneWidget);
    await expectLater(
      find.byType(Overlay).first,
      matchesGoldenFile('goldens/settings-end-phone-dark.png'),
    );
  }, tags: ['golden']);

  testWidgets('one back history restores settings and returns tabs to Home', (
    t,
  ) async {
    await mount(t);
    expect(canPop(t), isTrue);
    await appearance(t);
    expect(canPop(t), isFalse);
    await back(t);
    expect(find.text('Colour').hitTestable(), findsOneWidget);
    await back(t);
    expect(canPop(t), isTrue);
    await tap(t, find.byTooltip('Library'));
    await tap(t, find.byTooltip('Downloads'));
    await back(t);
    expect(canPop(t), isTrue);
  });
  // The list's scroll offset and a fold's open state must not share one storage slot.
  testWidgets('Settings survives inner pages, scrolling and open folds', (
    t,
  ) async {
    await mount(t);
    f.setCrashes(['Closed unexpectedly']);
    f.setAppUpdate('available', version: '9.9.9', notes: 'Fixes');
    final list = find.byType(Scrollable).first;
    Future<void> toTop() async {
      await t.drag(list, const Offset(0, 4000));
      await t.pumpAndSettle();
      expect(t.takeException(), isNull);
      expect(find.text('Colour').hitTestable(), findsOneWidget);
    }

    Future<void> visit(String page) async {
      await t.scrollUntilVisible(find.text(page), 260, scrollable: list);
      await tap(t, find.text(page));
      await back(t);
      expect(t.takeException(), isNull);
      await toTop();
    }

    await tap(t, find.byTooltip('Settings'));
    for (final page in ['Colour', 'Equalizer', 'Source status']) {
      await visit(page);
    }
    // Opened folds, then leaving at once: the page must still come back.
    await t.scrollUntilVisible(
      find.text('Crash reports'),
      260,
      scrollable: list,
    );
    await tap(t, find.text('Crash reports'));
    await t.drag(list, const Offset(0, 4000));
    await t.pumpAndSettle();
    await tap(t, find.byTooltip('Home'));
    await tap(t, find.byTooltip('Settings'));
    expect(t.takeException(), isNull);
    await toTop();
    await f.commands.setUiPref(
      commandId: 'hex',
      key: customColourKey,
      value: '#9489D1',
    );
    await f.commands.setUiPref(
      commandId: 'custom',
      key: colourProfileKey,
      value: 'custom',
    );
    await t.pumpAndSettle();
    await visit('Colour');
  });
  testWidgets('Queue returns to player and a sheet closes first', (t) async {
    await mount(t, motion: false);
    await open(t);
    await tap(t, find.byTooltip('Queue').last);
    await back(t);
    await tap(t, find.byTooltip('More options'));
    expect(find.text('Song details'), findsOneWidget);
    await back(t);
    expect(find.byTooltip('More options'), findsOneWidget);
    await tap(t, find.text('Playing on'));
    expect(find.bySemanticsLabel(RegExp('Volume')), findsWidgets);
    await back(t);
    await back(t);
    expect(canPop(t), isTrue);
  });
  testWidgets('short drag and seek stay open, distance and velocity dismiss', (
    t,
  ) async {
    await mount(t);
    await open(t);
    final start = f.playback.current.positionMs;
    await t.drag(find.byType(Slider), const Offset(90, 4));
    await t.pumpAndSettle();
    expect(f.playback.current.positionMs, isNot(start));
    await t.timedDrag(
      find.text('Playing on'),
      const Offset(0, 65),
      const Duration(milliseconds: 600),
    );
    await t.pumpAndSettle();
    expect(canPop(t), isFalse);
    await t.timedDrag(
      find.text('Playing on'),
      const Offset(0, 270),
      const Duration(seconds: 1),
    );
    await t.pumpAndSettle();
    expect(canPop(t), isTrue);
    await open(t);
    await t.fling(find.text('Playing on'), const Offset(0, 110), 1500);
    await t.pumpAndSettle();
    expect(canPop(t), isTrue);
  });
  testWidgets('desktop Escape respects input focus', (t) async {
    await mount(t, size: const Size(1280, 845));
    await tap(t, find.text('Search').first);
    await tap(t, find.byType(TextField).first);
    await t.sendKeyEvent(LogicalKeyboardKey.escape);
    await t.pumpAndSettle();
    expect(canPop(t), isFalse);
    await tap(t, find.text('Library').first);
    await t.sendKeyEvent(LogicalKeyboardKey.escape);
    await t.pumpAndSettle();
    expect(canPop(t), isTrue);
  });
  for (final size in [const Size(384, 845), const Size(360, 640)]) {
    for (final scale in [1.0, 1.5, 2.0]) {
      testWidgets('player four artists $size scale $scale', (t) async {
        await mount(t, size: size, scale: scale, long: true);
        if (scale == 1) {
          expect(find.byType(SingleChildScrollView), findsNothing);
          expect(find.byTooltip('Queue').hitTestable(), findsOneWidget);
        }
        for (final text in [
          'Back',
          'More options',
          'Unlike',
          'Play',
          'Lyrics',
          'Equalizer',
          'Queue',
          'Save offline',
          'Next',
          'Previous',
          'Back ten seconds',
          'Forward ten seconds',
        ]) {
          expect(find.byTooltip(text), findsOneWidget);
        }
        expect(t.takeException(), isNull);
      });
    }
  }
  testWidgets('player safe area reference', (t) async {
    await mount(t, long: true);
    await t.runAsync(() async {
      await precacheImage(
        const AssetImage('assets/cover1.jpg'),
        t.element(find.byType(Scaffold)),
      );
    });
    await t.pumpAndSettle();
    await expectLater(
      find.byType(Scaffold),
      matchesGoldenFile('goldens/song-reference.png'),
    );
  }, tags: ['golden']);
  testWidgets(
    'picker preview and wheel cancel, code saves raw and applies readable colour',
    (t) async {
      await mount(t);
      await appearance(t);
      await t.tap(find.text('Your colour'));
      await t.pumpAndSettle();
      final wheel = find.byKey(const ValueKey('wheel'));
      final before = t.getCenter(wheel);
      await t.drag(wheel, const Offset(30, 90));
      await t.pumpAndSettle();
      expect(t.getCenter(wheel), before);
      await tap(t, find.byTooltip('Hue and saturation'));
      expect(find.byKey(const ValueKey('Hue')), findsOneWidget);
      expect(find.byKey(const ValueKey('Saturation')), findsOneWidget);
      await t.pumpAndSettle();
      expect(find.text('Use this colour'), findsOneWidget);
      await tap(t, find.text('Cancel'));
      expect(f.uiPrefs.current[customColourKey], isNull);
      for (final code in ['#0000FF', '#000000']) {
        await t.tap(find.text('Your colour'));
        await t.pumpAndSettle();
        await tap(t, find.textContaining('#').first);
        await t.enterText(find.byType(TextFormField), code);
        await t.pump();
        await tap(t, find.text('Preview'));
        expect(find.textContaining('Made a little lighter'), findsOneWidget);
        await tap(t, find.text('Use this colour'));
        expect(f.uiPrefs.current[customColourKey], code);
        expect(f.uiPrefs.current[colourProfileKey], 'custom');
        expect(
          Theme.of(t.element(find.byType(Scaffold))).colorScheme.primary,
          readableAccent(customAccent(f.uiPrefs.current)!),
        );
      }
    },
  );
  testWidgets('large text player pulls down from the top only', (t) async {
    await mount(t, size: const Size(360, 640), scale: 2);
    await open(t);
    final scroll = find.byType(SingleChildScrollView).last;
    await t.timedDrag(
      scroll,
      const Offset(0, -165),
      const Duration(milliseconds: 500),
    );
    await t.pumpAndSettle();
    await t.timedDrag(
      scroll,
      const Offset(0, 60),
      const Duration(milliseconds: 500),
    );
    await t.pumpAndSettle();
    expect(canPop(t), isFalse);
    await t.timedDragFrom(
      const Offset(160, 100),
      const Offset(0, 440),
      const Duration(seconds: 1),
    );
    await t.pumpAndSettle();
    expect(canPop(t), isTrue);
  });
  testWidgets('a vertical drag on the seek slider does not dismiss', (t) async {
    await mount(t);
    await open(t);
    await t.fling(find.byType(Slider), const Offset(0, 250), 1300);
    await t.pumpAndSettle();
    expect(find.byTooltip('More options'), findsOneWidget);
  });
  testWidgets('picker supports large text and keyboard adjustments', (t) async {
    await mount(t, scale: 2);
    await appearance(t);
    await tap(t, find.text('Your colour'));
    await tap(t, find.byTooltip('Hue and saturation'));
    final hue = find.byKey(const ValueKey('Hue'));
    final focus = t
        .widget<FocusableActionDetector>(
          find.descendant(
            of: hue,
            matching: find.byType(FocusableActionDetector),
          ),
        )
        .focusNode!;
    focus.requestFocus();
    await t.pumpAndSettle();
    final initial = t.widget<Slider>(hue).value;
    await t.sendKeyEvent(LogicalKeyboardKey.arrowRight);
    await t.pumpAndSettle();
    expect(t.widget<Slider>(hue).value, isNot(initial));
    await back(t);
    expect(f.uiPrefs.current[customColourKey], isNull);
  });
  testWidgets('handle dismisses the picker without applying a colour', (
    t,
  ) async {
    await mount(t);
    await appearance(t);
    await tap(t, find.text('Your colour'));
    final sheet = find.byType(BottomSheet);
    final start = t.getTopLeft(sheet) + Offset(t.getSize(sheet).width / 2, 16);
    await t.flingFrom(start, const Offset(0, 400), 1400);
    await t.pumpAndSettle();
    expect(sheet, findsNothing);
    expect(f.uiPrefs.current[customColourKey], isNull);
  });
  testWidgets('phone tabs, settings and compact player fit at large scale', (
    t,
  ) async {
    await mount(t, scale: 2);
    final label = t.renderObject<RenderBox>(find.text('Downloads').last);
    expect(
      label.localToGlobal(label.size.topRight(Offset.zero)).dx,
      lessThanOrEqualTo(380.01),
    );
    for (final name in ['Home', 'Search', 'Queue', 'Library', 'Downloads']) {
      await tap(t, find.text(name).last);
      expect(find.byTooltip('Settings'), findsOneWidget);
      expect(find.byTooltip('Refresh Home'), findsNothing);
      expect(t.getSize(find.byTooltip(name).last).height, 64);
      expect(
        t
            .getSize(
              find
                  .ancestor(
                    of: find.byTooltip('Next'),
                    matching: find.byType(Stack),
                  )
                  .first,
            )
            .height,
        64,
      );
    }
  });
  testWidgets('picker reference', (t) async {
    await mount(t);
    await appearance(t);
    await t.tap(find.text('Your colour'));
    await t.pumpAndSettle();
    await expectLater(
      find.byType(MaterialApp),
      matchesGoldenFile('goldens/colour-picker.png'),
    );
  }, tags: ['golden']);
}
