part of '../ui.dart';

ThemeData skin(
  Brightness brightness, {
  bool oled = false,
  Color accent = const Color(0xffd3f785),
  LumaTokens tokens = const LumaTokens(),
}) {
  if (oled) brightness = Brightness.dark;
  final dark = brightness == Brightness.dark;
  final hue = HSLColor.fromColor(accent);
  final profile = ColourProfile.values
      .where((p) => p.accent == accent)
      .firstOrNull;
  final classic = profile == ColourProfile.lime;
  final primary = dark ? accent : profile?.lightPrimary ?? _lightPrimary(hue);
  final ink = dark
      ? (profile?.darkOnPrimary ?? const Color(0xff101112))
      : const Color(0xffffffff);
  final palette =
      ColorScheme.fromSeed(seedColor: accent, brightness: brightness).copyWith(
        primary: primary,
        surfaceTint: classic ? null : primary,
        onPrimary: ink,
        surface: oled
            ? const Color(0xff000000)
            : Color(dark ? 0xff101112 : 0xfff8f9f5),
        onSurface: Color(dark ? 0xfff7f7f5 : 0xff141711),
        onSurfaceVariant: Color(dark ? 0xffb6b9bf : 0xff525751),
        surfaceContainer: Color(dark ? 0xff1c1e20 : 0xffe9ede5),
      );
  return ThemeData(
    extensions: [
      tokens.copyWith(
        downloadStart:
            profile?.downloadStart ??
            Color.lerp(accent, const Color(0xffffffff), .2),
        downloadEnd:
            profile?.downloadEnd ??
            Color.lerp(const Color(0xff000000), accent, .8),
        downloadInk: profile?.downloadInk ?? hue.withLightness(.08).toColor(),
      ),
    ],
    // Preserve the original Material defaults for the existing Lime skin.
    cardTheme: classic
        ? null
        : CardThemeData(
            color: palette.surfaceContainer,
            surfaceTintColor: primary,
            elevation: 1,
          ),
    focusColor: classic ? null : primary.withValues(alpha: .24),
    inputDecorationTheme: classic
        ? null
        : InputDecorationThemeData(
            focusedBorder: OutlineInputBorder(
              borderRadius: BorderRadius.circular(tokens.searchRadius),
              borderSide: BorderSide(
                color: primary,
                width: tokens.spinnerStroke,
              ),
            ),
          ),
    sliderTheme: classic
        ? null
        : SliderThemeData(
            activeTrackColor: primary,
            thumbColor: primary,
            overlayColor: primary.withValues(alpha: .14),
          ),
    progressIndicatorTheme: classic
        ? null
        : ProgressIndicatorThemeData(color: primary),
    textSelectionTheme: classic
        ? null
        : TextSelectionThemeData(
            cursorColor: primary,
            selectionColor: primary.withValues(alpha: .28),
            selectionHandleColor: primary,
          ),
    colorScheme: palette,
    scaffoldBackgroundColor: palette.surface,
    fontFamily: tokens.family,
    fontFamilyFallback: const [
      'packages/ui/NotoSansMalayalam',
      'packages/ui/NotoSansTamil',
      'packages/ui/NotoSansDevanagari',
    ],
  );
}

// Find the brightest passing tone while keeping hue and saturation fixed.
// Check the actual 8-bit colour that the display will render.
Color _lightPrimary(HSLColor hue) {
  const surface = Color(0xfff8f9f5);
  final limit = (surface.computeLuminance() + .05) / 4.5 - .05;
  var low = 0.0, high = hue.lightness;
  var best = const Color(0xff000000);
  for (var i = 0; i < 12; i++) {
    final mid = (low + high) / 2;
    final candidate = Color(hue.withLightness(mid).toColor().toARGB32());
    if (candidate.computeLuminance() <= limit) {
      low = mid;
      best = candidate;
    } else {
      high = mid;
    }
  }
  return best;
}

extension Tokens on BuildContext {
  LumaTokens get tokens =>
      Theme.of(this).extension<LumaTokens>() ?? const LumaTokens();
  SizedBox get gap => SizedBox.square(dimension: tokens.space);
  Duration get motion =>
      MediaQuery.disableAnimationsOf(this) ? Duration.zero : tokens.duration;
  ColorScheme get colors => Theme.of(this).colorScheme;
  TextStyle get headline => TextStyle(
    fontWeight: FontWeight.w800,
    fontSize: tokens.heading,
    letterSpacing: tokens.tracking,
    color: colors.onSurface,
  );
  TextStyle get detail =>
      TextStyle(color: colors.onSurfaceVariant, fontSize: tokens.caption);
  bool get large =>
      MediaQuery.textScalerOf(this).scale(tokens.body) > tokens.largeThreshold;
}
