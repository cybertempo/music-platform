part of '../ui.dart';

Widget playlistPane(Luma l, String id) => Builder(
  builder: (c) => watch(
    l.api.playlist(id),
    (p) => p == null
        ? const Text('Unavailable')
        : _lazyRows(
            padding: EdgeInsets.all(c.tokens.spaceL),
            header: [top(c, p.title)],
            count: p.entries.length,
            row: (c, i) {
              final e = p.entries[i];
              return KeyedSubtree(
                key: ValueKey(e.entryId),
                child: songRow(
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
              );
            },
          ),
  ),
);
