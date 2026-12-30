part of '../ui.dart';

Widget songRow(
  BuildContext c,
  Luma l,
  TrackView t, {
  VoidCallback? onTap,
  Widget? trailing,
  String? extra,
  bool menu = true,
}) => Builder(
  builder: (anchor) {
    void open() => l.parts.songMenu(anchor, l, t);
    final info = Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        l.parts.meta(c, l, t, false),
        if (extra != null) Text(extra, style: c.detail),
      ],
    );
    final below =
        trailing != null &&
        ((c.large && trailing is! Text) || trailing is Wrap);
    return Padding(
      padding: EdgeInsets.symmetric(vertical: c.tokens.rowInset),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Row(
            children: [
              Expanded(
                child: Semantics(
                  button: onTap != null,
                  label: [
                    t.title,
                    ?t.romanizedTitle,
                    ...t.artists.map((a) => a.name),
                    if (t.liked) 'Liked',
                    ?extra,
                  ].join(', '),
                  excludeSemantics: true,
                  onTap: onTap,
                  onLongPress: menu ? open : null,
                  child: InkWell(
                    onTap: onTap,
                    onLongPress: menu ? open : null,
                    onSecondaryTap: menu ? open : null,
                    child: Row(
                      children: [
                        l.parts.artwork(c, l, t, c.tokens.thumbnail),
                        SizedBox(width: c.tokens.spaceM),
                        Expanded(child: info),
                        if (t.liked) _heart(c),
                      ],
                    ),
                  ),
                ),
              ),
              if (!below && trailing != null) trailing,
              if (menu) _moreSong(l, t),
            ],
          ),
          if (below) Align(alignment: Alignment.centerRight, child: trailing),
        ],
      ),
    );
  },
);
