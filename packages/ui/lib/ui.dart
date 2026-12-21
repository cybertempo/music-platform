import 'package:app_api/app_api.dart';
import 'package:material_ui/material_ui.dart' hide RepeatMode;
import 'package:flutter/services.dart';
import 'package:flutter/scheduler.dart';
part 'src/player.dart';
part 'src/discovery.dart';
part 'src/layout.dart';

typedef ArtBuilder = Widget Function(ArtworkHandle? handle);

enum Slot { mini, player, search, queue }

typedef Block = Widget Function(BuildContext context, Luma luma);

final class Luma {
  Luma(this.api, this.art, {Map<Slot, Block> overrides = const {}})
    : blocks = {
        Slot.mini: mini,
        Slot.player: player,
        Slot.search: searchPage,
        Slot.queue: queuePage,
        ...overrides,
      };
  final AppApi api;
  final ArtBuilder art;
  final Map<Slot, Block> blocks;
  static int _seq = 0;
  String get id => '${DateTime.now().microsecondsSinceEpoch}-${_seq++}';
  Commands get cmd => api.commands;
  Widget block(Slot slot) => Builder(builder: (c) => blocks[slot]!(c, this));
}

ThemeData skin(Brightness brightness) {
  final dark = brightness == Brightness.dark;
  final palette =
      ColorScheme.fromSeed(
        seedColor: const Color(0xffd3f785),
        brightness: brightness,
      ).copyWith(
        primary: Color(dark ? 0xffd3f785 : 0xff3e6105),
        onPrimary: Color(dark ? 0xff18220f : 0xffffffff),
        surface: Color(dark ? 0xff101112 : 0xfff8f9f5),
        onSurface: Color(dark ? 0xfff7f7f5 : 0xff141711),
        onSurfaceVariant: Color(dark ? 0xffb6b9bf : 0xff525751),
        surfaceContainer: Color(dark ? 0xff1c1e20 : 0xffe9ede5),
      );
  return ThemeData(
    colorScheme: palette,
    scaffoldBackgroundColor: palette.surface,
    fontFamily: 'packages/ui/Manrope',
    fontFamilyFallback: const [
      'packages/ui/NotoSansMalayalam',
      'packages/ui/NotoSansTamil',
      'packages/ui/NotoSansDevanagari',
    ],
  );
}

extension Tokens on BuildContext {
  ColorScheme get colors => Theme.of(this).colorScheme;
  TextStyle get headline => TextStyle(
    fontWeight: FontWeight.w800,
    fontSize: 24,
    letterSpacing: -.8,
    color: colors.onSurface,
  );
  TextStyle get detail =>
      TextStyle(color: colors.onSurfaceVariant, fontSize: 13);
  bool get large => MediaQuery.textScalerOf(this).scale(14) > 20;
}

const gap = SizedBox(height: 16, width: 16);
Widget watch<T>(Read<T> read, Widget Function(T) draw) => StreamBuilder<T>(
  stream: read.changes,
  builder: (_, _) => draw(read.current),
);
String timeLabel(int ms) =>
    '${ms ~/ 60000}:${(ms ~/ 1000 % 60).toString().padLeft(2, "0")}';
String explain(ErrorCode reason) => switch (reason) {
  ErrorCode.stale_revision =>
    'Queue changed. Review the new order and try again.',
  ErrorCode.network => 'Connection failed. Try again.',
  ErrorCode.offline => 'Offline. Choose a saved track.',
  ErrorCode.source_down => 'This source is temporarily down.',
  ErrorCode.rate_limited => 'Too many requests. Try later.',
  ErrorCode.extractor_outdated => 'This source needs an update.',
  ErrorCode.unavailable => 'This version is unavailable.',
  ErrorCode.not_found => 'That item is no longer here.',
  ErrorCode.forbidden => 'Access denied.',
  ErrorCode.storage_full => 'Free some storage and try again.',
  ErrorCode.cancelled => 'Cancelled.',
  ErrorCode.invalid => 'Check your selection.',
  ErrorCode.internal => 'Something went wrong. Try again.',
  ErrorCode.needs_sign_in => 'Sign in to continue.',
  ErrorCode.server_unreachable => 'Server unreachable.',
  ErrorCode.permission_needed => 'Permission needed.',
  ErrorCode.cycle_rejected => 'These tracks would form a loop.',
  ErrorCode.unsupported => 'Coming later',
};
void notice(BuildContext c, String text) {
  ScaffoldMessenger.of(c)
    ..hideCurrentSnackBar()
    ..showSnackBar(SnackBar(content: Text(text)));
}

Future<bool> send(BuildContext c, Future<Reply> result) async {
  final r = await result;
  if (r is Rejected) {
    if (c.mounted) notice(c, explain(r.reason));
    return false;
  }
  return true;
}

Widget action(String name, IconData icon, VoidCallback? tap, {Color? color}) =>
    IconButton(
      tooltip: name,
      icon: Icon(icon, color: color),
      onPressed: tap,
    );
Widget top(BuildContext c, String name, [Widget? trailing]) => Row(
  children: [
    Expanded(child: Text(name, style: c.headline)),
    ?trailing,
  ],
);
Widget cover(Luma l, TrackView t, double size) => ClipRRect(
  borderRadius: BorderRadius.circular(size > 100 ? 22 : 9),
  child: SizedBox.square(dimension: size, child: l.art(t.artwork)),
);
Widget info(BuildContext c, TrackView t, {bool big = false}) => Column(
  mainAxisSize: MainAxisSize.min,
  crossAxisAlignment: CrossAxisAlignment.start,
  children: [
    Text(
      t.title,
      style: TextStyle(fontSize: big ? 25 : 16, fontWeight: FontWeight.w800),
      maxLines: 2,
      overflow: TextOverflow.ellipsis,
    ),
    if (t.romanizedTitle != null)
      Text(
        t.romanizedTitle!,
        style: TextStyle(color: c.colors.primary, fontSize: 13),
        maxLines: 2,
        overflow: TextOverflow.ellipsis,
      ),
    Text(
      t.artists.join(', '),
      style: c.detail,
      maxLines: 2,
      overflow: TextOverflow.ellipsis,
    ),
  ],
);
Widget songRow(
  BuildContext c,
  Luma l,
  TrackView t, {
  VoidCallback? onTap,
  Widget? trailing,
  String? extra,
}) => Padding(
  padding: const EdgeInsets.symmetric(vertical: 5),
  child: Row(
    children: [
      Expanded(
        child: InkWell(
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.symmetric(vertical: 6),
            child: Row(
              children: [
                cover(l, t, 50),
                gap,
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      info(c, t),
                      if (extra != null) Text(extra, style: c.detail),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
      ?trailing,
    ],
  ),
);
