part of '../ui.dart';

Widget playlistPane(Luma l, String id) => Builder(
  builder: (c) => watch(
    l.api.playlist(id),
    (p) => p == null
        ? const Text('Unavailable')
        : ListView(
            padding: EdgeInsets.all(c.tokens.spaceL),
            children: [
              top(c, p.title),
              for (final (i, e) in p.entries.indexed)
                songRow(
                  c,
                  l,
                  e.track,
                  onTap: () => send(
                    c,
                    l.cmd.playCollection(
                      commandId: l.id,
                      kind: 'playlist',
                      id: id,
                      startIndex: i,
                      shuffle: false,
                    ),
                  ),
                ),
            ],
          ),
  ),
);
