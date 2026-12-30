part of '../ui.dart';

ThemeData skin(
  Brightness brightness, {
  bool oled = false,
  Color? accent,
  ColourProfile profile = ColourProfile.lime,
  LumaTokens tokens = const LumaTokens(),
}) {
  if (oled) brightness = Brightness.dark;
  final dark = brightness == Brightness.dark;
  final custom = accent != null;
  final preset = custom ? null : profile;
  final tintCards = preset?.tintCards ?? true;
  final picked = accent ?? profile.accent;
  accent = custom ? readableAccent(picked) : picked;
  final hue = HSLColor.fromColor(accent);
  final primary = dark
      ? accent
      : preset?.lightPrimary ??
            _lightPrimary(HSLColor.fromColor(picked), custom: custom);
  final ink = dark
      ? (preset?.darkOnPrimary ?? const Color(0xff101112))
      : const Color(0xffffffff);
  final palette =
      ColorScheme.fromSeed(seedColor: accent, brightness: brightness).copyWith(
        primary: primary,
        surfaceTint: tintCards ? primary : null,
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
            preset?.downloadStart ??
            Color.lerp(accent, const Color(0xffffffff), .2),
        downloadEnd:
            preset?.downloadEnd ??
            Color.lerp(const Color(0xff000000), accent, .8),
        downloadInk: preset?.downloadInk ?? hue.withLightness(.08).toColor(),
      ),
    ],
    listTileTheme: const ListTileThemeData(
      contentPadding: EdgeInsets.zero,
      minTileHeight: LumaTokens.singleRowHeight,
      minLeadingWidth: 32,
      horizontalTitleGap: 16,
    ),
    cardTheme: CardThemeData(
      color: palette.surfaceContainer,
      surfaceTintColor: Colors.transparent,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(tokens.radiusM),
      ),
      margin: EdgeInsets.zero,
      elevation: 0,
    ),
    focusColor:
        (dark ? preset?.darkFocus : preset?.lightFocus) ??
        primary.withValues(alpha: .24),
    inputDecorationTheme: InputDecorationThemeData(
      focusedBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(tokens.searchRadius),
        borderSide: BorderSide(color: primary, width: tokens.spinnerStroke),
      ),
    ),
    sliderTheme: SliderThemeData(
      padding: EdgeInsets.zero,
      activeTrackColor: primary,
      thumbColor: primary,
    ),
    progressIndicatorTheme: ProgressIndicatorThemeData(color: primary),
    textSelectionTheme: TextSelectionThemeData(
      cursorColor: primary,
      selectionColor: primary.withValues(
        alpha: preset?.selectionOpacity ?? .28,
      ),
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
Color _lightPrimary(HSLColor hue, {bool custom = false}) {
  final surface = Color(custom ? 0xffe9ede5 : 0xfff8f9f5);
  final limit = (surface.computeLuminance() + .05) / 4.5 - .05;
  var low = 0.0, high = custom ? 1.0 : hue.lightness;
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
