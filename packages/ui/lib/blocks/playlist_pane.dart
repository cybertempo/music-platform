part of '../ui.dart';

Widget playlistPane(Luma l, String id) => watch(
  l.api.playlist(id),
  (p) => Builder(
    builder: (c) {
      if (p == null) return _loadingCollection('playlist');
      void play(int index, bool shuffle) => send(
        c,
        l.cmd.playCollection(
          commandId: l.id,
          kind: 'playlist',
          id: id,
          startIndex: index,
          shuffle: shuffle,
        ),
      );
      return _lazyRows(
        padding: EdgeInsets.all(c.tokens.spaceL),
        header: [
          _collectionHeader(
            c,
            l,
            art: p.artwork,
            title: p.title,
            subtitle: [
              if (p.owner.isNotEmpty) p.owner,
              '${p.entries.length} tracks',
              _length(p.totalDuration),
            ].join(' · '),
            fallback: Icons.queue_music,
            play: p.entries.isEmpty ? null : (shuffle) => play(0, shuffle),
          ),
          if (p.entries.isEmpty) const Text('This playlist is empty'),
        ],
        count: p.entries.length,
        row: (ctx, i) {
          final e = p.entries[i];
          return KeyedSubtree(
            key: ValueKey(e.entryId),
            child: songRow(ctx, l, e.track, onTap: () => play(i, false)),
          );
        },
      );
    },
  ),
);
