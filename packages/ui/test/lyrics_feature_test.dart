import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:ui/ui.dart';

void main() {
  late FakeAppApi f;
  late Luma l;
  setUp(() {
    f = FakeAppApi();
    l = Luma(f, (_) => const SizedBox());
  });
  tearDown(() => f.dispose());
  Future<void> show(WidgetTester t, Slot slot) async {
    await t.pumpWidget(MaterialApp(home: Scaffold(body: l.block(slot))));
    await t.pumpAndSettle();
    if (slot == Slot.settings &&
        f.features.current.any((x) => x.id == 'lyrics'))
      await t.scrollUntilVisible(
        find.text('Show the words while a song plays'),
        180,
        scrollable: find.byType(Scrollable).first,
      );
  }

  testWidgets(
    'only lyrics is exposed and its switch follows the current feature',
    (t) async {
      f.setFeatures([
        (
          id: 'internal',
          name: 'Internal feature',
          on: true,
          milestone: 'M1',
          description: '',
        ),
        ...f.features.current,
      ]);
      await show(t, Slot.settings);
      expect(find.text('Internal feature'), findsNothing);
      expect(find.text('Show the words while a song plays'), findsOneWidget);
      for (final on in [false, true]) {
        await t.tap(find.text('Lyrics'));
        await t.pumpAndSettle();
        expect(f.features.current.last.on, on);
        expect(f.features.current.first.on, isTrue);
        expect(
          t
              .widget<SwitchListTile>(
                find.widgetWithText(SwitchListTile, 'Lyrics'),
              )
              .value,
          on,
        );
      }
    },
  );
  for (final missing in [false, true]) {
    testWidgets(
      'lyrics ${missing ? "missing" : "off"} hides player, page and desktop tab',
      (t) async {
        if (missing) {
          f.setFeatures([]);
        } else {
          await f.commands.setFeature(
            commandId: 'off',
            id: 'lyrics',
            on: false,
          );
        }
        await show(t, Slot.settings);
        expect(find.text('Lyrics'), missing ? findsNothing : findsOneWidget);
        await show(t, Slot.player);
        expect(find.byTooltip('Lyrics'), findsNothing);
        await show(t, Slot.lyrics);
        expect(find.textContaining('quiet road'), findsNothing);
        t.view.devicePixelRatio = 1;
        t.view.physicalSize = const Size(1280, 844);
        addTearDown(t.view.reset);
        await show(t, Slot.desktop);
        expect(find.text('Lyrics'), findsNothing);
        expect(find.text('Queue'), findsWidgets);
      },
    );
  }
  testWidgets(
    'removing lyrics closes an open phone sheet without leaving the player',
    (t) async {
      await show(t, Slot.player);
      await t.tap(find.byTooltip('Lyrics'));
      await t.pumpAndSettle();
      expect(find.textContaining('quiet road'), findsOneWidget);
      f.setFeatures([]);
      await t.pumpAndSettle();
      expect(find.byTooltip('Lyrics'), findsNothing);
      expect(find.byType(CloseButton), findsNothing);
      expect(find.byTooltip('More options').hitTestable(), findsOneWidget);
    },
  );
}
