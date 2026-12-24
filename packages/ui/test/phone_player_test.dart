import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:ui/ui.dart';

void main() {
  testWidgets(
    'phone player opens synced lyrics and closes back to the same recording',
    (t) async {
      final f = FakeAppApi();
      addTearDown(f.dispose);
      final l = Luma(f, (_) => const SizedBox());
      t.view.devicePixelRatio = 1;
      t.view.physicalSize = const Size(390, 844);
      addTearDown(t.view.reset);
      await t.pumpWidget(
        MaterialApp(home: Scaffold(body: l.block(Slot.player))),
      );
      final before = f.playback.current;
      await t.tap(find.byTooltip('Lyrics'));
      await t.pumpAndSettle();
      expect(find.textContaining('quiet road'), findsOneWidget);
      await t.tap(find.textContaining('morning').first);
      await t.pumpAndSettle();
      expect(f.playback.current.positionMs, isNot(before.positionMs));
      await t.tap(find.byType(CloseButton));
      await t.pumpAndSettle();
      expect(find.byTooltip('Lyrics'), findsOneWidget);
      expect(f.playback.current.entryId, before.entryId);
    },
  );
}
