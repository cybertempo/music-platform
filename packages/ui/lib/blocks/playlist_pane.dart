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
      final editable =
          l.supports(UiCapability.createPlaylist) &&
          p.editable &&
          id != offlineLibraryId;
      final header = <Widget>[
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
        if (p.description.isNotEmpty) Text(p.description),
        if (id != offlineLibraryId) ...[
          Wrap(
            spacing: c.tokens.spaceS,
            children: [
              for (final a in _playlistActions(c, l, id))
                TextButton.icon(
                  onPressed: a.run,
                  icon: Icon(a.icon),
                  label: Text(a.name),
                ),
              if (editable) ...[
                TextButton(
                  onPressed: () async {
                    final name = await _playlistText(
                      c,
                      'Rename playlist',
                      initial: p.title,
                    );
                    if (name != null && c.mounted)
                      send(
                        c,
                        l.cmd.renamePlaylist(
                          commandId: l.id,
                          id: id,
                          name: name,
                          expectedRevision: p.revision,
                        ),
                      );
                  },
                  child: const Text('Rename'),
                ),
                TextButton(
                  onPressed: () async {
                    final text = await _playlistText(
                      c,
                      'Description',
                      initial: p.description,
                      empty: true,
                    );
                    if (text != null && c.mounted)
                      send(
                        c,
                        l.cmd.setPlaylistDescription(
                          commandId: l.id,
                          id: id,
                          text: text,
                          expectedRevision: p.revision,
                        ),
                      );
                  },
                  child: const Text('Description'),
                ),
                TextButton(
                  onPressed: () async {
                    final nav = Navigator.of(c);
                    final route = ModalRoute.of(c);
                    if (await send(
                          c,
                          l.cmd.deletePlaylist(
                            commandId: l.id,
                            id: id,
                            expectedRevision: p.revision,
                          ),
                        ) &&
                        route?.isCurrent == true &&
                        nav.mounted &&
                        nav.canPop())
                      nav.pop();
                  },
                  child: const Text('Delete playlist'),
                ),
              ] else if (l.supports(UiCapability.createPlaylist)) ...[
                watch(l.api.library, (v) {
                  final saved = v.playlists.any((x) => x.playlistId == id);
                  return TextButton(
                    onPressed: () => send(
                      c,
                      saved
                          ? l.cmd.removePlaylistFromLibrary(
                              commandId: l.id,
                              playlistId: id,
                            )
                          : l.cmd.addPlaylistToLibrary(
                              commandId: l.id,
                              playlistId: id,
                            ),
                    ),
                    child: Text(
                      saved ? 'Remove from library' : 'Add to library',
                    ),
                  );
                }),
                TextButton(
                  onPressed: () => _confirm(
                    c,
                    l.cmd.duplicatePlaylist(
                      commandId: l.id,
                      id: id,
                      expectedRevision: p.revision,
                    ),
                    'Playlist copied',
                  ),
                  child: const Text('Make a copy I can edit'),
                ),
              ],
            ],
          ),
        ],
        if (p.entries.isEmpty) const Text('This playlist is empty'),
      ];
      void move(int index, int to) {
        if (index == to) return;
        send(
          c,
          l.cmd.movePlaylistEntry(
            commandId: l.id,
            id: id,
            entryId: p.entries[index].entryId,
            toIndex: to,
            expectedRevision: p.revision,
          ),
        );
      }

      Widget row(BuildContext ctx, int i) {
        final e = p.entries[i];
        return Row(
          key: ValueKey(e.entryId),
          children: [
            if (editable)
              _dragDot(
                ctx,
                i,
                e.track.title,
                p.entries.length,
                (to) => move(i, to),
              ),
            Expanded(
              child: songRow(
                ctx,
                l,
                e.track,
                onTap: () => play(i, false),
                trailing: editable
                    ? action(
                        'Remove ${e.track.title} from playlist',
                        Icons.remove_circle_outline,
                        () => send(
                          ctx,
                          l.cmd.removeFromPlaylist(
                            commandId: l.id,
                            id: id,
                            entryIds: [e.entryId],
                            expectedRevision: p.revision,
                          ),
                        ),
                      )
                    : null,
              ),
            ),
          ],
        );
      }

      if (!editable)
        return _lazyRows(
          padding: _pagePadding(c),
          header: header,
          count: p.entries.length,
          row: row,
        );
      return ReorderableListView.builder(
        padding: _pagePadding(c),
        header: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: header,
        ),
        buildDefaultDragHandles: false,
        itemCount: p.entries.length,
        itemBuilder: row,
        onReorderItem: move,
      );
    },
  ),
);
