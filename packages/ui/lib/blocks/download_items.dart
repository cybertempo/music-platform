part of '../ui.dart';

Widget downloadItems(
  BuildContext c,
  Luma l,
  Tile tile,
  Map<String, String> pins,
) {
  final occurrences = <String, int>{};
  final keys = [
    for (final x in tile.items)
      ValueKey((
        tile.playlistId,
        x.track.trackId,
        occurrences.update(x.track.trackId, (n) => n + 1, ifAbsent: () => 0),
      )),
  ];
  return Builder(
    builder: (ctx) => _lazyRows(
      padding: _pagePadding(c),
      header: [
        top(ctx, tile.title),
        if (tile.playlistId != offlineLibraryId && _playlistActionsEnabled(l))
          Wrap(
            children: [
              for (final a in _playlistActions(ctx, l, tile.playlistId))
                TextButton.icon(
                  onPressed: a.run,
                  icon: Icon(a.icon),
                  label: Text(a.name),
                ),
            ],
          ),
        if (l.supports(UiCapability.retryMissing) &&
            tile.playlistId != offlineLibraryId &&
            tile.total != tile.ready)
          TextButton(
            onPressed: () => send(
              ctx,
              l.cmd.retryMissing(commandId: l.id, playlistId: tile.playlistId),
            ),
            child: const Text('Retry missing'),
          ),
      ],
      count: tile.items.length,
      row: (ctx, i) {
        final x = tile.items[i];
        final ready = x.state == OfflineState.ready;
        void play() =>
            send(ctx, l.cmd.play(commandId: l.id, trackId: x.track.trackId));
        return KeyedSubtree(
          key: keys[i],
          child: songRow(
            ctx,
            l,
            x.track,
            extra: [
              _displayLabel(x.state.name),
              ?x.reason,
              if (x.pinReasons.manual) 'Saved manually',
              if (x.pinReasons.automatic) 'Automatic',
              for (final id in x.pinReasons.playlistIds) pins[id] ?? 'Playlist',
            ].join(' · '),
            onTap: ready ? play : null,
            trailing: Wrap(
              children: [
                if (ready)
                  action('Play ${x.track.title}', Icons.play_arrow, play),
                action(
                  'Offline extras for ${x.track.title}',
                  Icons.info_outline,
                  () => _sheet(
                    ctx,
                    watch(
                      l.api.offlineExtras(x.track.trackId),
                      (extras) => ListView(
                        padding: _pagePadding(c),
                        children: [
                          top(ctx, x.track.title),
                          Text(
                            'Audio · ${_displayLabel(x.state.name)}',
                            style: ctx.detail,
                          ),
                          c.gap,
                          for (final e in extras)
                            ListTile(
                              title: Text(extrasNames[e.kind.index]),
                              subtitle: Text(
                                '${_displayLabel(e.state.name)} · ${e.reason ?? "${e.storageUsed ~/ 1000} KB"}',
                              ),
                            ),
                        ],
                      ),
                    ),
                  ),
                ),
                if (!x.pinReasons.manual ||
                    l.supports(UiCapability.removeDownload))
                  action(
                    x.pinReasons.manual
                        ? 'Remove personal pin'
                        : 'Save individually',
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
                                : l.cmd.save(
                                    commandId: l.id,
                                    trackId: x.track.trackId,
                                  ),
                          ),
                  ),
              ],
            ),
          ),
        );
      },
    ),
  );
}
