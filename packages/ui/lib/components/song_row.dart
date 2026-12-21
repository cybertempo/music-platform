part of '../ui.dart';

Widget songRow(
  BuildContext c,
  Luma l,
  TrackView t, {
  VoidCallback? onTap,
  Widget? trailing,
  String? extra,
}) => Padding(
  padding: EdgeInsets.symmetric(vertical: c.tokens.rowInset),
  child: Row(
    children: [
      Expanded(
        child: Semantics(
          button: onTap != null,
          label: [
            t.title,
            ?t.romanizedTitle,
            ...t.artists.map((a) => a.name),
            ?extra,
          ].join(", "),
          excludeSemantics: true,
          onTap: onTap,
          child: InkWell(
            onTap: onTap,
            child: Padding(
              padding: EdgeInsets.symmetric(vertical: c.tokens.spaceXs),
              child: Row(
                children: [
                  l.parts.artwork(c, l, t, c.tokens.thumbnail),
                  c.gap,
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        l.parts.meta(c, l, t, false),
                        if (extra != null) Text(extra, style: c.detail),
                      ],
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
      ?trailing,
    ],
  ),
);
