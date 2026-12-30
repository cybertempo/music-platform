import 'package:app_api/app_api.dart';
import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:ui/ui.dart';

class _Snapshot implements Read<DataSaver> {
  const _Snapshot(this.current);
  @override
  final DataSaver current;
  @override
  Stream<DataSaver> get changes => const Stream.empty();
}

class _Device extends FakeAppApi {
  _Device(DataSaver state) : dataSaver = _Snapshot(state);
  @override
  final Read<DataSaver> dataSaver;
}

void main() {
  const next = 'Applies from the next song.';
  Future<void> mount(
    WidgetTester t,
    FakeAppApi f,
    Slot slot, {
    bool wide = false,
    double scale = 1,
    Brightness brightness = Brightness.dark,
  }) async {
    final size = wide ? const Size(1120, 844) : const Size(360, 640);
    t.view.devicePixelRatio = 1;
    t.view.physicalSize = size;
    addTearDown(t.view.reset);
    await t.pumpWidget(
      MaterialApp(
        theme: skin(brightness),
        home: Scaffold(
          body: MediaQuery(
            data: MediaQueryData(
              size: size,
              textScaler: TextScaler.linear(scale),
            ),
            child: Luma(f, (_) => const SizedBox()).block(slot),
          ),
        ),
      ),
    );
    await t.pumpAndSettle();
  }

  testWidgets(
    'Settings offers a single Data saver group independent of downloads',
    (t) async {
      final f = FakeAppApi();
      addTearDown(f.dispose);
      await mount(t, f, Slot.settings);
      await t.scrollUntilVisible(
        find.text('Data saver'),
        200,
        scrollable: find.byType(Scrollable).first,
      );
      await t.pumpAndSettle();
      expect(find.text('Data saver'), findsOneWidget);
      expect(find.widgetWithText(SwitchListTile, 'Data saver'), findsNothing);
      await t.tap(find.text('Always'));
      await t.pumpAndSettle();
      expect(f.dataSaver.current.active, isTrue);
      expect(f.downloadSettings.current.quality, Quality.best);
    },
  );
  testWidgets(
    'Off defaults to best quality and only changes during playback show one notice',
    (t) async {
      final f = FakeAppApi();
      addTearDown(f.dispose);
      await mount(t, f, Slot.dataSaver);
      expect(f.dataSaver.current.mode, DataSaverMode.off);
      expect(find.text('Always the best quality.'), findsOneWidget);
      await t.tap(find.text('On mobile data'));
      await t.pumpAndSettle();
      expect(f.dataSaver.current.mode, DataSaverMode.mobileData);
      expect(find.text(next), findsNothing);
      await f.commands.resume(commandId: 'resume');
      final before = f.playback.current;
      await t.tap(find.text('Always'));
      await t.pumpAndSettle();
      expect(f.dataSaver.current.mode, DataSaverMode.always);
      expect(f.playback.current, before);
      expect(f.downloadSettings.current.quality, Quality.best);
      expect(find.text(next), findsOneWidget);
      await t.tap(find.text('Always'));
      await t.pump(const Duration(seconds: 5));
      await t.pumpAndSettle();
      expect(find.text(next), findsNothing);
      await f.commands.pause(commandId: 'pause');
    },
  );
  for (final wide in [false, true]) {
    for (final brightness in Brightness.values) {
      testWidgets('live connection and shortcut wide=$wide $brightness', (
        t,
      ) async {
        final f = FakeAppApi();
        addTearDown(f.dispose);
        await mount(
          t,
          f,
          Slot.player,
          wide: wide,
          brightness: brightness,
          scale: 2,
        );
        final icon = find.byTooltip('Data saver');
        expect(icon, findsNothing);
        await f.commands.setDataSaver(
          commandId: 'mobile',
          mode: DataSaverMode.mobileData,
        );
        await t.pumpAndSettle();
        expect(icon, findsNothing);
        f.setOnMobileData(true);
        await t.pumpAndSettle();
        expect(icon, findsOneWidget);
        await t.tap(icon);
        await t.pumpAndSettle();
        expect(find.text('Data saver'), findsOneWidget);
        await t.tap(find.text('Always'));
        await t.pumpAndSettle();
        expect(f.dataSaver.current.mode, DataSaverMode.always);
        await t.binding.handlePopRoute();
        await t.pumpAndSettle();
        f.setOnMobileData(false);
        await t.pumpAndSettle();
        expect(icon, findsOneWidget);
        f.showLooseMoment('Quiet');
        await t.pumpAndSettle();
        expect(icon, findsOneWidget);
        await f.commands.setDataSaver(
          commandId: 'off',
          mode: DataSaverMode.off,
        );
        await t.pumpAndSettle();
        expect(icon, findsNothing);
      });
      testWidgets(
        'availability, unknown connection and active status wide=$wide $brightness',
        (t) async {
          for (final available in [false, true]) {
            for (final mode in DataSaverMode.values) {
              final f = _Device((
                available: available,
                mode: mode,
                active: mode != DataSaverMode.always,
                knowsConnection: false,
              ));
              addTearDown(f.dispose);
              await mount(
                t,
                f,
                Slot.dataSaver,
                wide: wide,
                brightness: brightness,
                scale: 2,
              );
              expect(
                find.text('Data saver'),
                available ? findsOneWidget : findsNothing,
              );
              final mobile = available && mode == DataSaverMode.mobileData;
              expect(
                find.text('On mobile data'),
                mobile ? findsOneWidget : findsNothing,
              );
              expect(
                find.text("This device can't tell mobile data from Wi-Fi"),
                mobile ? findsOneWidget : findsNothing,
              );
              if (available)
                expect(
                  t
                      .widget<RadioGroup<DataSaverMode>>(
                        find.byType(RadioGroup<DataSaverMode>),
                      )
                      .groupValue,
                  mode,
                );
              await mount(
                t,
                f,
                Slot.player,
                wide: wide,
                brightness: brightness,
                scale: 2,
              );
              expect(
                find.byTooltip('Data saver'),
                available && f.dataSaver.current.active
                    ? findsOneWidget
                    : findsNothing,
              );
            }
          }
        },
      );
    }
  }
  testWidgets('player device stays centered with data saver and Moment mode', (
    t,
  ) async {
    final f = FakeAppApi();
    addTearDown(f.dispose);
    await f.commands.setDataSaver(
      commandId: 'always',
      mode: DataSaverMode.always,
    );
    await mount(t, f, Slot.player);
    expect(t.getCenter(find.text('Playing on')).dx, closeTo(180, .1));
    f.showLooseMoment('Quiet');
    await t.pumpAndSettle();
    expect(t.getCenter(find.text('Playing on')).dx, closeTo(180, .1));
  });
}
