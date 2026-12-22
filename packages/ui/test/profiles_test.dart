import 'package:app_api/testing/fake_app_api.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:ui/ui.dart';

double contrast(Color a, Color b) {
  final x = a.computeLuminance() + .05, y = b.computeLuminance() + .05;
  return x > y ? x / y : y / x;
}

void main() {
  test('palette IDs are unique and missing or invalid values select Lime', () {
    expect(ColourProfile.values.map((p) => p.name).toSet(), hasLength(20));
    for (final prefs in <Map<String, Object>>[
      {},
      {colourProfileKey: 'unknown'},
      {colourProfileKey: 5},
    ]) {
      expect(ColourProfile.fromPrefs(prefs), ColourProfile.lime);
    }
  });
  test('Lime retains the original theme and download colours', () {
    final dark = skin(Brightness.dark);
    expect(dark.colorScheme.primary, const Color(0xffd3f785));
    expect(dark.colorScheme.onPrimary, const Color(0xff18220f));
    expect(skin(Brightness.light).colorScheme.primary, const Color(0xff3e6105));
    final t = dark.extension<LumaTokens>()!;
    expect(t.downloadStart, const Color(0xffe3ff93));
    expect(t.downloadEnd, const Color(0xff247663));
    expect(t.downloadInk, const Color(0xff102e1a));
  });
  for (final p in ColourProfile.values) {
    test('${p.name} dark, OLED and light contrast', () {
      final dark = skin(Brightness.dark, accent: p.accent);
      final oled = skin(Brightness.dark, accent: p.accent, oled: true);
      final light = skin(Brightness.light, accent: p.accent);
      expect(dark.colorScheme.surface, const Color(0xff101112));
      expect(oled.colorScheme.surface, const Color(0xff000000));
      for (final t in [dark, oled]) {
        final c = t.colorScheme;
        expect(c.surfaceContainer, const Color(0xff1c1e20));
        expect(c.primary, p.accent);
        expect(
          c.onPrimary,
          p == ColourProfile.lime
              ? const Color(0xff18220f)
              : const Color(0xff101112),
        );
        for (final bg in [c.surface, c.surfaceContainer, c.onPrimary]) {
          expect(contrast(c.primary, bg), greaterThanOrEqualTo(7));
        }
      }
      for (final t in [dark, oled, light]) {
        final c = t.colorScheme;
        if (p != ColourProfile.lime) {
          expect(t.sliderTheme.thumbColor, c.primary);
          expect(t.progressIndicatorTheme.color, c.primary);
          expect(t.textSelectionTheme.cursorColor, c.primary);
        }
        final tokens = t.extension<LumaTokens>()!;
        // The download icon is centered, never drawn at the dark edge.
        for (final bg in [
          tokens.downloadStart,
          Color.lerp(tokens.downloadStart, tokens.downloadEnd, .5)!,
          if (p != ColourProfile.lime) tokens.downloadEnd,
        ]) {
          expect(contrast(tokens.downloadInk, bg), greaterThanOrEqualTo(3));
        }
      }
      final c = light.colorScheme;
      expect(contrast(c.primary, c.surface), greaterThanOrEqualTo(4.5));
      expect(contrast(c.primary, c.onPrimary), greaterThanOrEqualTo(4.5));
      if (p != ColourProfile.lime)
        expect(
          (HSLColor.fromColor(c.primary).hue - HSLColor.fromColor(p.accent).hue)
              .abs(),
          lessThan(5),
        );
    });
  }
  testWidgets(
    'Settings selection is spoken, updates immediately and survives remount',
    (t) async {
      final api = FakeAppApi();
      addTearDown(api.dispose);
      final l = Luma(api, (_) => const SizedBox());
      Widget shell() => MaterialApp(
        theme: skin(Brightness.dark, oled: true),
        home: LumaShell(l),
      );
      await t.pumpWidget(shell());
      await t.pumpAndSettle();
      await t.tap(find.byTooltip('Settings'));
      await t.pumpAndSettle();
      await t.scrollUntilVisible(
        find.text('Appearance'),
        300,
        scrollable: find.byType(Scrollable).first,
      );
      await t.pumpAndSettle();
      await t.tap(find.text('Appearance'));
      await t.pumpAndSettle();
      final sky = find.bySemanticsLabel('Sky');
      expect(
        t.getSemantics(sky),
        isSemantics(isButton: true, isSelected: false),
      );
      await t.tap(sky);
      await t.pumpAndSettle();
      expect(
        t.getSemantics(sky),
        isSemantics(isButton: true, isSelected: true),
      );
      expect(api.uiPrefs.current[colourProfileKey], 'sky');
      ColorScheme palette() =>
          Theme.of(t.element(find.byType(Scaffold).first)).colorScheme;
      expect(palette().primary, ColourProfile.sky.accent);
      expect(palette().surface, const Color(0xff000000));
      await t.pumpWidget(const SizedBox());
      await t.pumpWidget(shell());
      await t.pumpAndSettle();
      expect(palette().primary, ColourProfile.sky.accent);
      await api.commands.setUiPref(
        commandId: 'bad',
        key: colourProfileKey,
        value: 'old',
      );
      await t.pumpAndSettle();
      expect(palette().primary, ColourProfile.lime.accent);
    },
  );
}
