import 'dart:io';

import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:ui/ui.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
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
  test('UI boundary', () {
    for (final f
        in Directory('lib')
            .listSync(recursive: true)
            .whereType<File>()
            .where((f) => f.path.endsWith('.dart'))) {
      final imports = RegExp(r'''(?:import|export)\s+['"]([^'"]+)['"]''')
          .allMatches(f.readAsStringSync());
      for (final i in imports) {
        expect(
          i[1],
          matches(RegExp(r'^package:(flutter|material_ui|app_api)/')),
          reason: f.path,
        );
      }
    }
  });
  for (final slot in Slot.values) {
    for (final wide in [false, true]) {
      for (final brightness in Brightness.values) {
        testWidgets(
          '${slot.name} ${brightness.name} ${wide ? 'desktop' : 'phone'}',
          (tester) async {
            final api = FakeAppApi();
            addTearDown(api.dispose);
            final l = Luma(
              api,
              (h) => Image.asset(
                'assets/cover${(h as SampleArt).index}.jpg',
                fit: BoxFit.cover,
              ),
            );
            tester.view.devicePixelRatio = 1;
            tester.view.physicalSize = Size(
              wide ? 1120 : 390,
              slot == Slot.mini ? 120 : 844,
            );
            addTearDown(tester.view.reset);
            Future<void> paint(double scale) async {
              await tester.pumpWidget(
                MaterialApp(
                  debugShowCheckedModeBanner: false,
                  theme: skin(brightness),
                  home: Builder(
                    builder: (c) => MediaQuery(
                      data: MediaQuery.of(c)
                          .copyWith(textScaler: TextScaler.linear(scale)),
                      child: Scaffold(
                        body: Align(
                          alignment: Alignment.topCenter,
                          child: ConstrainedBox(
                            constraints: BoxConstraints(
                              maxWidth: wide ? 760 : 390,
                            ),
                            child: l.block(slot),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              );
              await tester.pumpAndSettle();
            }

            await paint(1);
            await tester.runAsync(() async {
              await Future.wait([
                for (int i = 0; i < 8; i++)
                  precacheImage(
                    AssetImage('assets/cover$i.jpg'),
                    tester.element(find.byType(Scaffold)),
                  ),
              ]);
            });
            await tester.pumpAndSettle();
            await expectLater(
              find.byType(Scaffold),
              matchesGoldenFile(
                'goldens/${slot.name}-${wide ? 'desktop' : 'phone'}-${brightness.name}.png',
              ),
            );
            if (slot == Slot.mini)
              tester.view.physicalSize = const Size(360, 260);
            await paint(2);
            expect(tester.takeException(), isNull);
          },
        );
      }
    }
  }
  testWidgets('search groups versions, play next handles stale revision', (
    t,
  ) async {
    final api = FakeAppApi();
    addTearDown(api.dispose);
    await t.pumpWidget(
      MaterialApp(home: LumaShell(Luma(api, (_) => const SizedBox()))),
    );
    await t.enterText(find.byType(TextFormField), 'Mazha');
    await t.pump(const Duration(milliseconds: 300));
    await t.pumpAndSettle();
    expect(api.search.current.items.single.length, 2);
    api.rejectNextEdit();
    await t.tap(find.byTooltip('Play next · മഴ').first);
    await t.pumpAndSettle();
    expect(find.textContaining('Queue changed'), findsOneWidget);
  });
}
