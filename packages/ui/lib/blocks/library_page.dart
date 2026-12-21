part of '../ui.dart';

Widget libraryPage(BuildContext c, Luma l) => watch(
  l.api.library,
  (s) => ListView(
    padding: EdgeInsets.all(c.tokens.spaceL),
    children: [
      top(
        c,
        'Library',
        action('Create playlist', Icons.add, () async {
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
      c.gap,
      FilledButton.tonalIcon(
        onPressed: () => _open(c, Slot.importLink),
        icon: Icon(Icons.link),
        label: const Text('Import from link'),
      ),
      c.gap,
      Text('Playlists', style: c.detail),
      for (final p in s.playlists)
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
          trailing: watch(l.api.downloads, (ds) {
            final pin = ds.tiles.any((t) => t.playlistId == p.playlistId);
            return action(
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
            );
          }),
        ),
      c.gap,
      Text('Local music', style: c.detail),
      for (final t in s.localFiles)
        songRow(
          c,
          l,
          t,
          onTap: () => send(c, l.cmd.play(commandId: l.id, trackId: t.trackId)),
        ),
      c.gap,
      Text('Listen Later · Coming later', style: c.detail),
    ],
  ),
);
