part of '../ui.dart';

ThemeData skin(
  Brightness brightness, {
  bool oled = false,
  LumaTokens tokens = const LumaTokens(),
}) {
  if (oled) brightness = Brightness.dark;
  final dark = brightness == Brightness.dark;
  final palette =
      ColorScheme.fromSeed(
        seedColor: const Color(0xffd3f785),
        brightness: brightness,
      ).copyWith(
        primary: Color(dark ? 0xffd3f785 : 0xff3e6105),
        onPrimary: Color(dark ? 0xff18220f : 0xffffffff),
        surface: oled
            ? const Color(0xff000000)
            : Color(dark ? 0xff101112 : 0xfff8f9f5),
        onSurface: Color(dark ? 0xfff7f7f5 : 0xff141711),
        onSurfaceVariant: Color(dark ? 0xffb6b9bf : 0xff525751),
        surfaceContainer: Color(dark ? 0xff1c1e20 : 0xffe9ede5),
      );
  return ThemeData(
    extensions: [tokens],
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
