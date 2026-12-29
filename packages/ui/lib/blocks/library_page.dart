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
                  String draft = '';
                  final name = await showDialog<String>(
                    context: c,
                    builder: (d) => StatefulBuilder(
                      builder: (ctx, refresh) {
                        void create() {
                          if (draft.isNotEmpty) Navigator.pop(d, draft);
                        }

                        return AlertDialog(
                          title: const Text('Playlist name'),
                          content: TextField(
                            autofocus: true,
                            onChanged: (v) => refresh(() => draft = v.trim()),
                            onSubmitted: (_) => create(),
                          ),
                          actions: [
                            TextButton(
                              onPressed: () => Navigator.pop(d),
                              child: const Text('Cancel'),
                            ),
                            FilledButton(
                              onPressed: draft.isEmpty ? null : create,
                              child: const Text('Create'),
                            ),
                          ],
                        );
                      },
                    ),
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
        return ListTile(
          key: ValueKey(p.playlistId),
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
        );
      },
    );
  }),
);
