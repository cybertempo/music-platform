part of '../ui.dart';

Widget _seekBar(BuildContext c, Luma l, Playback p) =>
    _Position(key: ValueKey(p.entryId), p: p, l: l);
