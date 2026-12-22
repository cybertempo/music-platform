part of '../ui.dart';

const colourProfileKey = 'appearance.colourProfile';

enum ColourProfile {
  lime(
    'Lime',
    Color(0xffd3f785),
    darkFocus: Color(0x1fffffff),
    lightFocus: Color(0x1f000000),
    selectionOpacity: .4,
    tintCards: false,
    lightPrimary: Color(0xff3e6105),
    darkOnPrimary: Color(0xff18220f),
    downloadStart: Color(0xffe3ff93),
    downloadEnd: Color(0xff247663),
    downloadInk: Color(0xff102e1a),
  ),
  mint('Mint', Color(0xff8ef5c4)),
  seafoam('Seafoam', Color(0xff6ee7d8)),
  aqua('Aqua', Color(0xff67e8f9)),
  sky('Sky', Color(0xff7cc4ff)),
  cornflower('Cornflower', Color(0xff9db4ff)),
  periwinkle('Periwinkle', Color(0xffb3a6ff)),
  lavender('Lavender', Color(0xffd0a8ff)),
  orchid('Orchid', Color(0xfff0a6f0)),
  pink('Pink', Color(0xffff9ec7)),
  rose('Rose', Color(0xffff8fa3)),
  coral('Coral', Color(0xffff9480)),
  peach('Peach', Color(0xffffb38a)),
  apricot('Apricot', Color(0xffffc670)),
  amber('Amber', Color(0xffffd25e)),
  lemon('Lemon', Color(0xfff2ec6b)),
  sage('Sage', Color(0xffb5d6a7)),
  sand('Sand', Color(0xffe3cfa8)),
  silver('Silver', Color(0xffcfd6de)),
  ice('Ice', Color(0xffc7ecff));

  const ColourProfile(
    this.label,
    this.accent, {
    this.tintCards = true,
    this.lightPrimary,
    this.darkFocus,
    this.lightFocus,
    this.selectionOpacity = .28,
    this.darkOnPrimary,
    this.downloadStart,
    this.downloadEnd,
    this.downloadInk,
  });
  final bool tintCards;
  final double selectionOpacity;
  final Color? darkFocus,
      lightFocus,
      lightPrimary,
      darkOnPrimary,
      downloadStart,
      downloadEnd,
      downloadInk;
  final String label;
  final Color accent;
  static ColourProfile fromPrefs(Map<String, Object> prefs) {
    final id = prefs[colourProfileKey];
    return values.where((p) => p.name == id).firstOrNull ?? lime;
  }
}
