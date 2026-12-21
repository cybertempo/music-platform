part of '../ui.dart';

Widget desktopPreview(BuildContext c, Luma l) => LayoutBuilder(
  builder: (ctx, d) => d.maxWidth >= c.tokens.desktop
      ? _desktop(ctx, l, Slot.search, (slot) => _open(ctx, slot))
      : l.block(Slot.search),
);
