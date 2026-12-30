part of '../ui.dart';

Widget libraryPage(BuildContext c, Luma l) => watch(
  l.api.library,
  (s) => watch(l.api.downloads, (ds) {
    final pins = ds.tiles.map((t) => t.playlistId).toSet();
    return _lazyRows(
      padding: _pagePadding(c),
      header: [
        top(
          c,
          'Library',
          settings: l,
          trailing: !l.supports(UiCapability.createPlaylist)
              ? null
              : action('Create playlist', Icons.add, () async {
                  final name = await _playlistText(
                    c,
                    'Playlist name',
                    submit: 'Create',
                  );
                  if (name != null && c.mounted)
                    send(c, l.cmd.createPlaylist(commandId: l.id, name: name));
                }),
        ),
        if (l.supports(UiCapability.importLink))
          FilledButton.tonalIcon(
            onPressed: () => _open(c, Slot.importLink),
            icon: Icon(Icons.link),
            label: const Text('Import from link'),
          ),
        ListTile(
          contentPadding: EdgeInsets.zero,
          minTileHeight: LumaTokens.rowHeight,
          leading: const Icon(Icons.folder_outlined),
          title: const Text('Local files'),
          trailing: const Icon(Icons.chevron_right),
          onTap: () => _sheet(c, l.block(Slot.localFiles)),
        ),
        if (s.likedSongs.isNotEmpty)
          ListTile(
            leading: const Icon(Icons.favorite),
            title: const Text('Liked songs'),
            trailing: const Icon(Icons.chevron_right),
            onTap: () => _sheet(
              c,
              Builder(
                builder: (ctx) => watch(
                  l.api.library,
                  (v) => _lazyRows(
                    padding: _pagePadding(ctx),
                    header: [top(ctx, 'Liked songs')],
                    count: v.likedSongs.length,
                    row: (row, i) {
                      final track = v.likedSongs[i];
                      return songRow(
                        row,
                        l,
                        track,
                        onTap: () => send(
                          row,
                          l.cmd.play(commandId: l.id, trackId: track.trackId),
                        ),
                      );
                    },
                  ),
                ),
              ),
            ),
          ),
        if (s.playlists.isNotEmpty)
          Padding(
            padding: const EdgeInsets.only(
              top: LumaTokens.sectionGap,
              bottom: LumaTokens.headingGap,
            ),
            child: _sectionHeading(c, 'Playlists'),
          ),
      ],
      count: s.playlists.length,
      row: (c, i) {
        final p = s.playlists[i];
        final pin = pins.contains(p.playlistId);
        return Column(
          key: ValueKey(p.playlistId),
          children: [
            ListTile(
              contentPadding: EdgeInsets.zero,
              leading: ClipRRect(
                borderRadius: BorderRadius.circular(c.tokens.radiusS),
                child: SizedBox.square(
                  dimension: c.tokens.playlistThumb,
                  child: l.art(p.artwork),
                ),
              ),
              title: Text(p.title),
              subtitle: Text('${p.entries.length} tracks · ${p.owner}'),
              onTap: () => _sheet(c, playlistPane(l, p.playlistId)),
              trailing:
                  p.playlistId == offlineLibraryId ||
                      !l.supports(
                        pin
                            ? UiCapability.removePlaylist
                            : UiCapability.savePlaylist,
                      )
                  ? null
                  : action(
                      pin ? 'Remove download' : 'Download playlist',
                      pin ? Icons.check_circle : Icons.download_outlined,
                      p.entries.isEmpty
                          ? null
                          : () => send(
                              c,
                              pin
                                  ? l.cmd.unsavePlaylist(
                                      commandId: l.id,
                                      playlistId: p.playlistId,
                                    )
                                  : l.cmd.savePlaylist(
                                      commandId: l.id,
                                      playlistId: p.playlistId,
                                    ),
                            ),
                    ),
            ),
            if (_playlistActionsEnabled(l) && p.playlistId != offlineLibraryId)
              Wrap(
                children: [
                  for (final a in _playlistActions(c, l, p.playlistId))
                    TextButton.icon(
                      onPressed: a.run,
                      icon: Icon(a.icon),
                      label: Text(a.name),
                    ),
                ],
              ),
          ],
        );
      },
    );
  }),
);
