part of '../ui.dart';

Widget albumPane(Luma l, String id) => watch(
  l.api.album(id),
  (album) => Builder(
    builder: (c) {
      if (album == null) return _loadingCollection('album');
      void play(int index, bool shuffle) => send(
        c,
        l.cmd.playCollection(
          commandId: l.id,
          kind: 'album',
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
            art: album.artwork,
            title: album.title,
            subtitle: [
              ...album.artists,
              if (album.year > 0) album.year.toString(),
              _length(album.totalDuration),
            ].join(' · '),
            play: album.tracks.isEmpty ? null : (shuffle) => play(0, shuffle),
          ),
          if (album.tracks.isEmpty) const Text('No tracks available'),
        ],
        count: album.tracks.length,
        row: (ctx, i) {
          final track = album.tracks[i];
          return KeyedSubtree(
            key: ValueKey((track.trackId, i)),
            child: songRow(
              ctx,
              l,
              track,
              onTap: () => play(i, false),
              trailing: Text(timeLabel(track.durationMs), style: ctx.detail),
            ),
          );
        },
      );
    },
  ),
);
