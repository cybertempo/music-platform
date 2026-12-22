part of '../ui.dart';

/// Build album covers a row at a time so enlarged titles can wrap naturally.
Widget _albumGrid(Luma l, List<MediaItem> items) => SliverLayoutBuilder(
  builder: (c, constraints) {
    final t = c.tokens;
    final gap = t.spaceM;
    final width = constraints.crossAxisExtent;
    final columns = ((width + gap) / (c.large ? t.largeTile : t.tile))
        .floor()
        .clamp(1, 5);
    final size = ((width - gap * (columns - 1)) / columns).clamp(
      0.0,
      t.largeTile,
    );
    return SliverList.builder(
      itemCount: (items.length / columns).ceil(),
      itemBuilder: (ctx, row) {
        final first = row * columns;
        return Padding(
          padding: EdgeInsets.only(bottom: gap),
          child: Wrap(
            spacing: gap,
            children: [
              for (final item in items.getRange(
                first,
                (first + columns).clamp(0, items.length),
              ))
                SizedBox(
                  key: ValueKey((item.kind, item.id)),
                  width: size,
                  child: InkWell(
                    borderRadius: BorderRadius.circular(t.radiusM),
                    onTap: () => _openResult(ctx, l, item),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        ClipRRect(
                          borderRadius: BorderRadius.circular(t.radiusM),
                          child: AspectRatio(
                            aspectRatio: 1,
                            child: item.artwork == null
                                ? ColoredBox(
                                    color: ctx.colors.surfaceContainer,
                                    child: Icon(
                                      Icons.album_outlined,
                                      size: t.brandIcon,
                                    ),
                                  )
                                : l.art(item.artwork),
                          ),
                        ),
                        SizedBox(height: t.spaceS),
                        Text(
                          item.title,
                          style: const TextStyle(fontWeight: FontWeight.w800),
                        ),
                        if (item.romanizedTitle != null)
                          Text(
                            item.romanizedTitle!,
                            style: TextStyle(color: ctx.colors.primary),
                          ),
                        if (item.subtitle.isNotEmpty)
                          Text(item.subtitle, style: ctx.detail),
                      ],
                    ),
                  ),
                ),
            ],
          ),
        );
      },
    );
  },
);
