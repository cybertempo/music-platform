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
    l = Luma(f, (_) => const SizedBox());
  });
  tearDown(() => f.dispose());
  Future<void> show(
    WidgetTester t,
    Slot slot, {
    TargetPlatform platform = TargetPlatform.android,
  }) async {
    await t.pumpWidget(
      MaterialApp(
        theme: skin(Brightness.dark).copyWith(platform: platform),
        home: Scaffold(body: ListView(children: [l.block(slot)])),
      ),
    );
    await t.pumpAndSettle();
  }

  Future<void> tap(WidgetTester t, String text) async {
    await t.tap(find.text(text));
    await t.pumpAndSettle();
  }

  testWidgets('channels, check, download and Android permission recovery', (
    t,
  ) async {
    await show(t, Slot.appUpdates);
    expect(find.text('Version 0.1.0'), findsOneWidget);
    expect(find.text('Up to date'), findsOneWidget);
    expect(find.text('Update'), findsNothing);
    for (final ch in ['Stable', 'Beta']) {
      await tap(t, ch);
      expect(f.appUpdate.current.channel, ch.toLowerCase());
      expect(
        t.widget<ChoiceChip>(find.widgetWithText(ChoiceChip, ch)).selected,
        isTrue,
      );
    }
    await tap(t, 'Check for updates');
    expect(f.updateChecks, 1);
    expect(find.text('Version 0.2.0 available'), findsOneWidget);
    const notes = '**Fixes** <b>plain</b>';
    f.setAppUpdate('available', version: '0.2.0', notes: notes);
    await t.pumpAndSettle();
    expect(find.text(notes), findsNothing);
    await tap(t, 'Release notes');
    expect(find.text(notes), findsOneWidget);
    await tap(t, 'Update');
    expect(f.updateOpens, 1);
    expect(find.text('Downloading…'), findsOneWidget);
    expect(
      t
          .widget<OutlinedButton>(
            find.widgetWithText(OutlinedButton, 'Check for updates'),
          )
          .onPressed,
      isNull,
    );
    expect(find.text('Update'), findsNothing);
    const permission = 'Allow Install unknown apps for Xendale.';
    f.setAppUpdate('ready', version: '0.2.0', reason: permission);
    await t.pumpAndSettle();
    expect(find.text('Ready to install'), findsOneWidget);
    expect(find.text(permission), findsOneWidget);
    await tap(t, 'Update');
    expect(f.updateOpens, 2);
  });
  testWidgets('unsupported disables commands and failed allows another check', (
    t,
  ) async {
    f.setAppUpdate('unsupported', reason: 'Test build');
    await show(t, Slot.appUpdates);
    expect(find.text('Test build'), findsOneWidget);
    expect(
      t.widget<OutlinedButton>(find.byType(OutlinedButton)).onPressed,
      isNull,
    );
    for (final chip in t.widgetList<ChoiceChip>(find.byType(ChoiceChip))) {
      expect(chip.onSelected, isNull);
    }
    f.setAppUpdate('failed', reason: 'Verification failed');
    await t.pumpAndSettle();
    expect(find.text('Verification failed'), findsOneWidget);
    await tap(t, 'Check for updates');
    expect(f.updateChecks, 1);
  });
  for (final wide in [false, true]) {
    testWidgets(
      'Settings indicator is dismissed once per version on ${wide ? "desktop" : "phone"}',
      (t) async {
        t.view.devicePixelRatio = 1;
        t.view.physicalSize = Size(wide ? 1280 : 390, 844);
        addTearDown(t.view.reset);
        Future<void> launch() async {
          await t.pumpWidget(MaterialApp(home: LumaShell(l, key: UniqueKey())));
          await t.pumpAndSettle();
        }

        await launch();
        expect(find.byType(Badge), findsNothing);
        for (final version in ['0.2.0', '0.3.0']) {
          f.setAppUpdate('available', version: version);
          await t.pumpAndSettle();
          expect(find.byType(Badge), findsOneWidget);
          await t.tap(
            wide ? find.text('Settings') : find.byTooltip('Settings'),
          );
          await t.pumpAndSettle();
          expect(
            find.textContaining('Version $version available'),
            findsOneWidget,
          );
          expect(find.byType(Badge), findsNothing);
          expect(f.uiPrefs.current.values, contains(version));
          await t.tap(find.textContaining('Version $version available'));
          await t.pumpAndSettle();
          expect(find.text('App updates'), findsOneWidget);
          await t.binding.handlePopRoute();
          await t.pumpAndSettle();
          await launch();
          expect(find.byType(Badge), findsNothing);
        }
        f.setAppUpdate('available', version: '0.2.0');
        await t.pumpAndSettle();
        expect(find.byType(Badge), findsNothing);
      },
    );
  }
  testWidgets(
    'unsupported diagnostics are hidden and each expansion refreshes the rows',
    (t) async {
      await show(t, Slot.crashReports);
      expect(find.text('Crash reports'), findsNothing);
      f.setCrashes([]);
      await t.pumpAndSettle();
      await tap(t, 'Crash reports');
      expect(f.diagnosticRuns, 1);
      expect(find.text('No crashes recorded'), findsOneWidget);
      await tap(t, 'Crash reports');
      expect(f.diagnosticRuns, 1);
      f.setCrashes(['first', 'second']);
      await t.pumpAndSettle();
      await tap(t, 'Crash reports');
      expect(f.diagnosticRuns, 2);
      expect(find.text('first'), findsOneWidget);
      expect(find.text('second'), findsOneWidget);
    },
  );
  for (final platform in [
    TargetPlatform.android,
    TargetPlatform.macOS,
    TargetPlatform.windows,
  ]) {
    testWidgets('export acknowledges on $platform', (t) async {
      f.setCrashes(['Closed unexpectedly']);
      await show(t, Slot.crashReports, platform: platform);
      await tap(t, 'Crash reports');
      await tap(t, 'Copy crash report');
      expect(f.diagnosticExports, 1);
      expect(
        find.text(
          platform == TargetPlatform.android
              ? 'Crash report copied — paste it to Claude'
              : 'Crash report saved',
        ),
        findsOneWidget,
      );
    });
  }
  testWidgets('cancel is silent and other rejections are explained', (t) async {
    f.setCrashes([]);
    await show(t, Slot.crashReports);
    await tap(t, 'Crash reports');
    f.diagnosticExportResult = const Rejected(ErrorCode.cancelled);
    await tap(t, 'Copy crash report');
    expect(find.byType(SnackBar), findsNothing);
    f.diagnosticExportResult = const Rejected(ErrorCode.storage_full);
    await tap(t, 'Copy crash report');
    expect(find.text(explain(ErrorCode.storage_full)), findsOneWidget);
  });
}
