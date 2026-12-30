import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:ui/ui.dart';

void main() {
  testWidgets('unsupported modes stay hidden on desktop', (t) async {
    await t.binding.setSurfaceSize(const Size(1280, 1200));
    addTearDown(() => t.binding.setSurfaceSize(null));
    final f = FakeAppApi();
    addTearDown(f.dispose);
    final l = Luma(f, (_) => const SizedBox());
    for (final slot in [Slot.settings, Slot.player]) {
      await t.pumpWidget(MaterialApp(home: Scaffold(body: l.block(slot))));
      await t.pumpAndSettle();
      expect(find.text('Passages & Waves'), findsNothing);
      expect(t.takeException(), isNull);
    }
  });

  testWidgets('release controls are hidden until supported', (t) async {
    final f = FakeAppApi(eqSupported: false);
    addTearDown(f.dispose);
    final l = Luma(f, (_) => const SizedBox(), capabilities: const {});
    Future<void> show(Slot slot) async {
      await t.pumpWidget(MaterialApp(home: Scaffold(body: l.block(slot))));
      await t.pumpAndSettle();
    }

    await show(Slot.settings);
    expect(find.byType(SwitchListTile), findsOneWidget);
    expect(find.text('Lyrics'), findsOneWidget);
    expect(find.byType(Slider), findsNothing);
    expect(find.text('Storage limit'), findsNothing);
    expect(find.text('Artwork'), findsNothing);
    await t.scrollUntilVisible(
      find.textContaining('Version '),
      240,
      scrollable: find.byType(Scrollable).first,
    );
    expect(find.textContaining('Version '), findsOneWidget);
    await show(Slot.eq);
    expect(find.textContaining('Coming later'), findsOneWidget);
    expect(find.byType(Slider), findsNothing);
    await show(Slot.library);
    for (final label in [
      'Create playlist',
      'Remove download',
      'Download playlist',
    ]) {
      expect(find.byTooltip(label), findsNothing);
    }
    expect(find.text('Import from link'), findsNothing);
    await show(Slot.importLink);
    expect(find.byType(EditableText), findsNothing);
    await show(Slot.queue);
    expect(find.text('Clear radio'), findsNothing);
    await show(Slot.lyrics);
    expect(find.text('0 ms'), findsNothing);
    expect(find.textContaining('quiet road'), findsOneWidget);
  });
  testWidgets('independent adapter capabilities do not enable other settings', (
    t,
  ) async {
    final f = FakeAppApi();
    addTearDown(f.dispose);
    final l = Luma(
      f,
      (_) => const SizedBox(),
      capabilities: const {UiCapability.wifiOnly},
    );
    await t.pumpWidget(
      MaterialApp(home: Scaffold(body: l.block(Slot.settings))),
    );
    await t.scrollUntilVisible(
      find.text('Wi-Fi only'),
      240,
      scrollable: find.byType(Scrollable).first,
    );
    await t.tap(find.text('Wi-Fi only'));
    await t.pumpAndSettle();
    expect(f.downloadSettings.current.wifiOnly, isFalse);
    expect(find.widgetWithText(SwitchListTile, 'Data saver'), findsNothing);
  });
}
