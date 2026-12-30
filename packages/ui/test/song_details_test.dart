import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:ui/ui.dart';

void main() {
  testWidgets(
    'player details keep the chosen track and receive later credits',
    (t) async {
      final f = FakeAppApi();
      addTearDown(f.dispose);
      final track = samples.first;
      final d = f.trackDetails(track.trackId).current!;
      f.publishDetails(track.trackId, null);
      await t.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: Luma(f, (_) => const SizedBox()).block(Slot.player),
          ),
        ),
      );
      await t.tap(find.byTooltip('More options'));
      await t.pumpAndSettle();
      await t.tap(find.text('Song details'));
      await t.pumpAndSettle();
      expect(find.text(track.title), findsWidgets);
      expect(find.text(track.romanizedTitle!), findsWidgets);
      expect(find.textContaining('Waiting for song'), findsOneWidget);
      f.publishDetails(track.trackId, d);
      await t.pumpAndSettle();
      expect(find.text('Singers'), findsOneWidget);
      expect(find.text('Composers'), findsOneWidget);
      await t.scrollUntilVisible(
        find.text('Lyricists'),
        130,
        scrollable: find.byType(Scrollable).last,
      );
      expect(find.text('Lyricists'), findsOneWidget);
      for (final credit in d.credits) {
        await t.scrollUntilVisible(
          find.text(credit),
          130,
          scrollable: find.byType(Scrollable).last,
        );
        await t.pumpAndSettle();
        expect(find.text(credit), findsOneWidget);
      }
      expect(f.playback.current.track!.trackId, track.trackId);
    },
  );
}
