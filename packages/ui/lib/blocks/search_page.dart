part of '../ui.dart';

Widget searchPage(BuildContext c, Luma l) => Padding(
  padding: EdgeInsets.all(c.tokens.spaceL),
  child: Column(
    children: [
      top(c, 'Search'),
      c.gap,
      TextFormField(
        initialValue: l.api.search.current.query,
        decoration: InputDecoration(
          prefixIcon: Icon(Icons.search),
          hintText: 'Songs, artists or albums',
          border: OutlineInputBorder(
            borderRadius: BorderRadius.all(
              Radius.circular(c.tokens.searchRadius),
            ),
          ),
        ),
        onChanged: (q) => send(
          c,
          l.cmd.search(
            commandId: l.id,
            query: q,
            kind: l.api.search.current.kind,
          ),
        ),
      ),
      c.gap,
      Expanded(
        child: watch(l.api.search, (s) {
          if (s.loading)
            return const Center(
              child: CircularProgressIndicator(semanticsLabel: 'Searching'),
            );
          return _lazyRows(
            padding: EdgeInsets.zero,
            header: [
              Wrap(
                children: [
                  for (final k in SearchKind.values)
                    ChoiceChip(
                      label: Text(k.name),
                      selected: k == s.kind,
                      onSelected: (_) => send(
                        c,
                        l.cmd.search(commandId: l.id, query: s.query, kind: k),
                      ),
                    ),
                ],
              ),
              for (final src in s.sources)
                if (!src.browsingUp || !src.audioUp)
                  Text(
                    '${src.source} · ${_sourceSummary(c, src)}',
                    style: c.detail,
                  ),
              Text(switch (s.kind) {
                SearchKind.albums ||
                SearchKind.artists ||
                SearchKind.playlists =>
                  s.items.length == 1
                      ? '1 ${s.kind.name.substring(0, s.kind.name.length - 1)}'
                      : '${s.items.length} ${s.kind.name}',
                _ =>
                  s.query.isEmpty
                      ? 'Explore recordings'
                      : '${s.groups.length} recordings',
              }, style: c.detail),
              if (s.items.isEmpty && s.groups.isEmpty)
                Padding(
                  padding: EdgeInsets.all(c.tokens.emptyInset),
                  child: Text('No matches. Try another spelling.'),
                ),
            ],
            count: s.groups.length + s.items.length,
            row: (c, index) {
              if (index < s.groups.length) {
                final g = s.groups[index];
                return KeyedSubtree(
                  key: ValueKey(g.recordingId),
                  child: l.parts.searchGroup(c, l, g),
                );
              }
              final item = s.items[index - s.groups.length];
              return ListTile(
                key: ValueKey((item.kind, item.id)),
                title: Text(item.title),
                subtitle: Text(
                  [?item.romanizedTitle, item.subtitle].join('\n'),
                ),
                trailing: const Icon(Icons.chevron_right),
                onTap: () => _openResult(c, l, item),
              );
            },
            footer: [
              if (s.hasMore)
                TextButton(
                  onPressed: () => send(
                    c,
                    l.cmd.loadMore(commandId: l.id, target: LoadTarget.search),
                  ),
                  child: const Text('Load more'),
                ),
            ],
          );
        }),
      ),
    ],
  ),
);

Future<void> _openResult(BuildContext c, Luma l, MediaItem item) async {
  final id = item.id;
  final ok = await send(c, switch (item.kind) {
    MediaKind.artist => l.cmd.openArtist(commandId: l.id, artistId: id),
    MediaKind.album => l.cmd.openAlbum(commandId: l.id, albumId: id),
    MediaKind.playlist => l.cmd.openPlaylist(commandId: l.id, playlistId: id),
    MediaKind.track => l.cmd.play(
      commandId: l.id,
      trackId: item.track?.trackId ?? id,
    ),
  });
  if (!ok || !c.mounted || item.kind == MediaKind.track) return;
  Widget tracks(String title, List<TrackView> rows) => _lazyRows(
    padding: EdgeInsets.all(c.tokens.spaceL),
    header: [top(c, title)],
    count: rows.length,
    row: (ctx, i) {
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
  _sheet(c, switch (item.kind) {
    MediaKind.artist => watch(
      l.api.artist(id),
      (a) => a == null
          ? const Text('Artist unavailable')
          : tracks(a.name, a.topTracks),
    ),
    MediaKind.album => watch(
      l.api.album(id),
      (a) => a == null
          ? const Text('Album unavailable')
          : tracks(a.title, a.tracks),
    ),
    MediaKind.playlist => playlistPane(l, id),
    MediaKind.track => const SizedBox.shrink(),
  });
}
