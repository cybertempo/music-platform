part of '../ui.dart';

Widget _artwork(BuildContext c, Luma l, TrackView t, double size) => ClipRRect(
  borderRadius: BorderRadius.circular(
    size > c.tokens.largeArt ? c.tokens.artRadius : c.tokens.thumbRadius,
  ),
  child: SizedBox.square(dimension: size, child: l.art(t.artwork)),
);
