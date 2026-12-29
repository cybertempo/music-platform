import 'package:app_api/app_api.dart';
import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:ui/ui.dart';

const lines = {
  '  (12) صباح صغير؟': TextDirection.rtl,
  'گلی کا نیلا دروازہ': TextDirection.rtl,
  'فارسی': TextDirection.rtl,
  'שלום': TextDirection.rtl,
  '7. Blue paper': TextDirection.ltr,
  'മഴത്തുള്ളി': TextDirection.ltr,
  'மழை': TextDirection.ltr,
  'कागज़': TextDirection.ltr,
  '٣ [قمر Blue صغير؟]': TextDirection.rtl,
  '♪ — 123': TextDirection.ltr,
};

class _Fixed implements Read<Lyrics> {
  _Fixed(this.current);
  @override
  final Lyrics current;
  @override
  Stream<Lyrics> get changes => const Stream.empty();
}

class _Api extends FakeAppApi {
  _Api(this.timed);
  final bool timed;
  @override
  Read<Lyrics> lyrics(String trackId) => _Fixed((
    plain: timed ? null : lines.keys.join('\r\n'),
    lines: [
      if (timed)
        for (final (i, text) in lines.keys.indexed)
          (startMs: i * 1000, text: text, secondLine: null),
    ],
    sourceLabel: 'Test',
    offsetMs: 0,
  ));
}

void main() {
  for (final timed in [false, true]) {
    for (final size in [
      const Size(384, 845),
      const Size(360, 640),
      const Size(1120, 844),
    ]) {
      for (final scale in [1.0, 2.0]) {
        testWidgets('mixed lyrics timed=$timed $size scale $scale', (t) async {
          final f = _Api(timed);
          addTearDown(f.dispose);
          t.view.devicePixelRatio = 1;
          t.view.physicalSize = size;
          addTearDown(t.view.reset);
          final l = Luma(f, (_) => const SizedBox());
          await t.pumpWidget(
            MaterialApp(
              theme: skin(Brightness.dark),
              home: Scaffold(
                body: MediaQuery(
                  data: MediaQueryData(
                    size: size,
                    textScaler: TextScaler.linear(scale),
                  ),
                  child: l.block(Slot.lyrics),
                ),
              ),
            ),
          );
          await t.pumpAndSettle();
          for (final e in lines.entries) {
            final text = t.widget<Text>(find.text(e.key));
            expect(text.textDirection, e.value);
            expect(text.textAlign, TextAlign.start);
          }
          expect(
            t
                .widget<Text>(find.text(f.playback.current.track!.title))
                .textDirection,
            TextDirection.ltr,
          );
          expect(t.takeException(), isNull);
        });
      }
    }
  }
}
