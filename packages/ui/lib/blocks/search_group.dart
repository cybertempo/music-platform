part of '../ui.dart';

Widget _searchGroup(BuildContext c, Luma l, SearchGroup g) => Container(
  margin: EdgeInsets.symmetric(vertical: c.tokens.unit8),
  decoration: BoxDecoration(
    color: c.colors.surfaceContainer,
    borderRadius: BorderRadius.circular(c.tokens.unit16),
  ),
  padding: EdgeInsets.symmetric(horizontal: c.tokens.unit10),
  child: Column(
    children: [
      if (!g.versions.any((v) => v.track.trackId == g.primary.trackId))
        songRow(
          c,
          l,
          g.primary,
          onTap: () =>
              send(c, l.cmd.play(commandId: l.id, trackId: g.primary.trackId)),
        ),
      for (final v in g.versions) l.parts.versionPicker(c, l, v.track, v.kind),
    ],
  ),
);
