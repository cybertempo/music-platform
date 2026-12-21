part of '../ui.dart';

Widget _meta(BuildContext c, Luma l, TrackView t, bool big) => Column(
  mainAxisSize: MainAxisSize.min,
  crossAxisAlignment: CrossAxisAlignment.start,
  children: [
    Text(
      t.title,
      style: TextStyle(
        fontSize: big ? c.tokens.title : c.tokens.body,
        fontWeight: FontWeight.w800,
      ),
      maxLines: 2,
      overflow: TextOverflow.ellipsis,
    ),
    if (t.romanizedTitle != null)
      Text(
        t.romanizedTitle!,
        style: TextStyle(color: c.colors.primary, fontSize: c.tokens.caption),
        maxLines: 2,
        overflow: TextOverflow.ellipsis,
      ),
    Text(
      t.artists.map((a) => a.name).join(', '),
      style: c.detail,
      maxLines: 2,
      overflow: TextOverflow.ellipsis,
    ),
  ],
);
