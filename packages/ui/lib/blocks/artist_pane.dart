part of '../ui.dart';

Widget artistPane(Luma l, String id) => watch(
  l.api.artist(id),
  (a) => Builder(
    builder: (c) {
      if (a == null) return _loadingCollection('artist');
      Widget heading(String name) => Padding(
        padding: EdgeInsets.symmetric(vertical: c.tokens.spaceM),
        child: Semantics(header: true, child: Text(name, style: c.headline)),
      );
      Widget songs(List<TrackView> rows) => SliverList.builder(
        itemCount: rows.length,
        itemBuilder: (ctx, i) {
          final t = rows[i];
          return KeyedSubtree(
            key: ValueKey(t.trackId),
            child: songRow(
              ctx,
              l,
              t,
              onTap: () =>
                  send(ctx, l.cmd.play(commandId: l.id, trackId: t.trackId)),
            ),
          );
        },
      );
      return CustomScrollView(
        slivers: [
          SliverPadding(
            padding: EdgeInsets.all(c.tokens.spaceL),
            sliver: SliverMainAxisGroup(
              slivers: [
                SliverToBoxAdapter(
                  child: _collectionHeader(
                    c,
                    l,
                    art: a.artwork,
                    title: a.name,
                    romanized: a.romanizedName,
                    subtitle: 'Artist',
                    fallback: Icons.person_outline,
                  ),
                ),
                if (a.topTracks.isNotEmpty) ...[
                  SliverToBoxAdapter(child: heading('Top songs')),
                  songs(a.topTracks),
                ],
                for (final section in [
                  ('Albums', a.albums),
                  ('Appears on', a.appearsOn),
                  ('Related artists', a.relatedArtists),
                ])
                  if (section.$2.isNotEmpty) ...[
                    SliverToBoxAdapter(child: heading(section.$1)),
                    if (section.$2.first.kind == MediaKind.album)
                      _albumGrid(l, section.$2)
                    else
                      SliverList.builder(
                        itemCount: section.$2.length,
                        itemBuilder: (ctx, i) {
                          final item = section.$2[i];
                          return ListTile(
                            key: ValueKey((item.kind, item.id)),
                            contentPadding: EdgeInsets.zero,
                            leading: ClipRRect(
                              borderRadius: BorderRadius.circular(
                                ctx.tokens.thumbRadius,
                              ),
                              child: SizedBox.square(
                                dimension: ctx.tokens.playlistThumb,
                                child: item.artwork == null
                                    ? Icon(
                                        item.kind == MediaKind.artist
                                            ? Icons.person_outline
                                            : Icons.album_outlined,
                                      )
                                    : l.art(item.artwork),
                              ),
                            ),
                            title: Text(item.title),
                            subtitle: Text(
                              [
                                ?item.romanizedTitle,
                                item.subtitle,
                              ].where((v) => v.isNotEmpty).join('\n'),
                            ),
                            trailing: const Icon(Icons.chevron_right),
                            onTap: () => _openResult(ctx, l, item),
                          );
                        },
                      ),
                  ],
                if (a.singles.isNotEmpty) ...[
                  SliverToBoxAdapter(child: heading('Singles')),
                  songs(a.singles),
                ],
              ],
            ),
          ),
        ],
      );
    },
  ),
);
