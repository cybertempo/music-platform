part of '../ui.dart';

class LumaTokens extends ThemeExtension<LumaTokens> {
  const LumaTokens({
    this.family = 'packages/ui/Manrope',
    this.duration = const Duration(milliseconds: 180),
    this.tick = const Duration(milliseconds: 100),
    this.curve = Curves.easeOutCubic,
    this.heading = 24,
    this.tracking = -0.8,
    this.caption = 13,
    this.title = 25,
    this.body = 16,
    this.largeThreshold = 23,
    this.space = 16,
    this.largeArt = 100,
    this.artRadius = 22,
    this.thumbRadius = 9,
    this.thumbnail = 50,
    this.artInset = 60,
    this.artLimit = 320,
    this.playerWidth = 490,
    this.desktop = 960,
    this.rail = 203,
    this.largeRail = 275,
    this.side = 310,
    this.largeSide = 330,
    this.unit5 = 5,
    this.unit6 = 6,
    this.unit22 = 22,
    this.unit2 = 2,
    this.unit14 = 14,
    this.unit10 = 10,
    this.unit18 = 18,
    this.unit8 = 8,
    this.unit16 = 16,
    this.unit26 = 26,
    this.unit20 = 20,
  });
  final String family;
  final Duration duration, tick;
  final Curve curve;
  final double heading,
      tracking,
      caption,
      title,
      body,
      largeThreshold,
      space,
      largeArt,
      artRadius,
      thumbRadius,
      thumbnail,
      artInset,
      artLimit,
      playerWidth,
      desktop,
      rail,
      largeRail,
      side,
      largeSide,
      unit5,
      unit6,
      unit22,
      unit2,
      unit14,
      unit10,
      unit18,
      unit8,
      unit16,
      unit26,
      unit20;
  @override
  LumaTokens copyWith() => this;
  @override
  LumaTokens lerp(LumaTokens? other, double t) =>
      t < 0.5 ? this : other ?? this;
}
