part of '../ui.dart';

Widget downloadItems(BuildContext c, Luma l, Tile tile) => Builder(
  builder: (ctx) => ListView(
    padding: EdgeInsets.all(c.tokens.spaceL),
    children: [
      top(ctx, tile.title),
      if (tile.playlistId != null && tile.total != tile.ready)
        TextButton(
          onPressed: () => send(
            ctx,
            l.cmd.retryMissing(commandId: l.id, playlistId: tile.playlistId!),
          ),
          child: const Text('Retry missing'),
        ),
      for (final x in tile.items)
        songRow(
          ctx,
          l,
          x.track,
          extra: [
            x.state.name,
            ?x.reason,
            if (x.pinReasons.manual) 'Saved manually',
            if (x.pinReasons.automatic) 'Automatic',
            for (final id in x.pinReasons.playlistIds)
              l.api.downloads.current.tiles
                      .where((it) => it.playlistId == id)
                      .firstOrNull
                      ?.title ??
                  'Playlist',
          ].join(' · '),
          onTap: () => _sheet(
            ctx,
            watch(
              l.api.offlineExtras(x.track.trackId),
              (extras) => ListView(
                padding: EdgeInsets.all(c.tokens.spaceL),
                children: [
                  top(ctx, x.track.title),
                  Text('Audio · ${x.state.name}', style: ctx.detail),
                  c.gap,
                  for (final e in extras)
                    ListTile(
                      title: Text(extrasNames[e.kind.index]),
                      subtitle: Text(
                        '${e.state.name} · ${e.reason ?? "${e.storageUsed ~/ 1000} KB"}',
                      ),
                    ),
                ],
              ),
            ),
          ),
          trailing: action(
            x.pinReasons.manual ? 'Remove personal pin' : 'Save individually',
            x.pinReasons.manual ? Icons.check_circle : Icons.download,
            x.track.reason != null
                ? null
                : () => send(
                    ctx,
                    x.pinReasons.manual
                        ? l.cmd.unsave(
                            commandId: l.id,
                            trackId: x.track.trackId,
                          )
                        : l.cmd.save(commandId: l.id, trackId: x.track.trackId),
                  ),
          ),
        ),
    ],
  ),
);
