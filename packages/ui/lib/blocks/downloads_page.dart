part of '../ui.dart';

Widget downloadsPage(BuildContext c, Luma l) => watch(
  l.api.downloads,
  (s) => LayoutBuilder(
    builder: (c, d) {
      final cols = (d.maxWidth / (c.large ? c.tokens.largeTile : c.tokens.tile))
          .floor()
          .clamp(1, 4);
      final width =
          (d.maxWidth -
              2 * c.tokens.pageInset -
              c.tokens.tileGap * (cols - 1)) /
          cols;
      final tiles = [
        ...s.tiles.where((t) => t.playlistId == offlineLibraryId),
        ...s.tiles.where((t) => t.playlistId != offlineLibraryId),
      ];
      return _lazyRows(
        padding: _pagePadding(c),
        header: [
          top(c, 'Downloads', settings: l),
          const SizedBox(height: LumaTokens.headingGap),
          if (tiles.isEmpty)
            const Text('Tap Save offline on a song to save it here.'),
        ],
        count: (tiles.length / cols).ceil(),
        row: (ctx, index) => Padding(
          key: ValueKey(tiles[index * cols].playlistId),
          padding: EdgeInsets.only(bottom: c.tokens.spaceL),
          child: Wrap(
            spacing: c.tokens.tileGap,
            runSpacing: c.tokens.spaceL,
            children: [
              for (final t in tiles.getRange(
                index * cols,
                ((index + 1) * cols).clamp(0, tiles.length),
              ))
                SizedBox(
                  key: ValueKey(t.playlistId),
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
                            : downloadItems(c, l, next, {
                                for (final tile in v.tiles)
                                  tile.playlistId: tile.title,
                              });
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
                            child:
                                t.playlistId == offlineLibraryId ||
                                    t.items.isEmpty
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
                        Row(
                          children: [
                            Expanded(
                              child: Text(
                                t.title,
                                style: const TextStyle(
                                  fontWeight: FontWeight.bold,
                                ),
                              ),
                            ),
                            if (t.playlistId != offlineLibraryId &&
                                _playlistActionsEnabled(l))
                              _playlistMenu(l, t.playlistId, t.title),
                          ],
                        ),
                        Text(
                          t.total == 0
                              ? 'Tap Save offline on a song to save it here.'
                              : t.ready == t.total
                              ? (t.total == 1 ? '1 song' : '${t.total} songs')
                              : '${t.ready} of ${t.total} ready',
                          style: c.detail,
                        ),
                      ],
                    ),
                  ),
                ),
            ],
          ),
        ),
      );
    },
  ),
);
