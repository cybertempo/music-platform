part of '../ui.dart';

Widget _searchGroup(BuildContext c, Luma l, SearchGroup g) => Container(
  margin: EdgeInsets.symmetric(vertical: c.tokens.spaceS),
  decoration: BoxDecoration(
    color: c.colors.surfaceContainer,
    borderRadius: BorderRadius.circular(c.tokens.radiusM),
  ),
  padding: EdgeInsets.symmetric(horizontal: c.tokens.spaceM),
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
