part of '../ui.dart';

Widget downloadsPage(BuildContext c, Luma l) => watch(
  l.api.downloads,
  (s) => LayoutBuilder(
    builder: (c, d) {
      final cols = (d.maxWidth / (c.large ? c.tokens.largeTile : c.tokens.tile))
          .floor()
          .clamp(1, 4);
      final width =
          (d.maxWidth - 2 * c.tokens.spaceL - c.tokens.tileGap * (cols - 1)) /
          cols;
      return ListView(
        padding: EdgeInsets.all(c.tokens.spaceL),
        children: [
          top(c, 'Downloads'),
          c.gap,
          Wrap(
            spacing: c.tokens.tileGap,
            runSpacing: c.tokens.spaceL,
            children: [
              for (final t in s.tiles)
                SizedBox(
                  width: width,
                  child: InkWell(
                    onTap: () => _sheet(
                      c,
                      watch(l.api.downloads, (v) {
                        final next = v.tiles
                            .where((it) => it.playlistId == t.playlistId)
                            .firstOrNull;
                        return next == null
                            ? const Text('Download removed')
                            : downloadItems(c, l, next);
                      }),
                    ),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        AspectRatio(
                          aspectRatio: 1,
                          child: ClipRRect(
                            borderRadius: BorderRadius.circular(
                              c.tokens.radiusM,
                            ),
                            child: t.playlistId == null || t.items.isEmpty
                                ? DecoratedBox(
                                    decoration: BoxDecoration(
                                      gradient: LinearGradient(
                                        begin: Alignment.topRight,
                                        end: Alignment.bottomLeft,
                                        colors: [
                                          c.tokens.downloadStart,
                                          c.tokens.downloadEnd,
                                        ],
                                      ),
                                    ),
                                    child: Icon(
                                      Icons.download_rounded,
                                      size: c.tokens.emptyArtIcon,
                                      color: c.tokens.downloadInk,
                                    ),
                                  )
                                : GridView.count(
                                    physics:
                                        const NeverScrollableScrollPhysics(),
                                    padding: EdgeInsets.zero,
                                    crossAxisCount: 2,
                                    children: [
                                      for (int i = 0; i < 4; i++)
                                        l.art(
                                          t
                                              .items[i % t.items.length]
                                              .track
                                              .artwork,
                                        ),
                                    ],
                                  ),
                          ),
                        ),
                        SizedBox(height: c.tokens.spaceM),
                        Text(
                          t.title,
                          style: const TextStyle(fontWeight: FontWeight.bold),
                        ),
                        Text('${t.ready} of ${t.total} ready', style: c.detail),
                      ],
                    ),
                  ),
                ),
            ],
          ),
        ],
      );
    },
  ),
);
