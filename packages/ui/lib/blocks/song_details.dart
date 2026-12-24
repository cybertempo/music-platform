part of '../ui.dart';

/// The adapter loads the base metadata, then publishes credits on the same read.
Widget songDetails(Luma l, TrackView track) => watch(
  l.api.trackDetails(track.trackId),
  (d) => Builder(
    builder: (c) {
      final metadata = [
        if ((d?.album ?? track.album.title).isNotEmpty)
          d?.album ?? track.album.title,
        if (d?.year != null) d!.year.toString(),
        if (d?.language?.isNotEmpty == true) d!.language!,
        if (d?.genre?.isNotEmpty == true) d!.genre!,
      ];
      final roles = [
        if (d != null) ...[
          ('Singers', d.singers),
          ('Composers', d.composers),
          ('Lyricists', d.lyricists),
        ],
      ];
      final credits =
          d?.credits.where((v) => v.trim().isNotEmpty).toSet() ?? <String>{};
      return ListView(
        padding: EdgeInsets.all(c.tokens.spaceL),
        children: [
          top(c, 'Song details', const CloseButton()),
          c.gap,
          _collectionHeader(
            c,
            l,
            art: track.artwork,
            title: d?.title ?? track.title,
            romanized: d?.romanizedTitle ?? track.romanizedTitle,
            subtitle:
                (d?.artists.isNotEmpty == true
                        ? d!.artists
                        : track.artists.map((a) => a.name))
                    .join(', '),
          ),
          if (metadata.isNotEmpty) Text(metadata.join(' · ')),
          Text(
            [
              _length(track.durationMs),
              track.sourceLabel,
            ].where((s) => s.isNotEmpty).join(' · '),
            style: c.detail,
          ),
          const Divider(),
          Semantics(header: true, child: Text('Credits', style: c.headline)),
          if (d == null)
            Text(
              'Waiting for song information. Reopen to retry.',
              style: c.detail,
            )
          else if (credits.isEmpty && roles.every((r) => r.$2.isEmpty))
            Text('No credits available yet.', style: c.detail),
          for (final role in roles)
            if (role.$2.isNotEmpty)
              ListTile(
                contentPadding: EdgeInsets.zero,
                title: Text(role.$1, style: c.detail),
                subtitle: Text(
                  role.$2.join(', '),
                  style: Theme.of(c).textTheme.bodyLarge,
                ),
              ),
          for (final credit in credits)
            Padding(
              padding: EdgeInsets.symmetric(vertical: c.tokens.spaceS),
              child: Text(credit),
            ),
        ],
      );
    },
  ),
);
