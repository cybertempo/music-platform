part of '../ui.dart';

Widget _dragDot(
  BuildContext c,
  int index,
  String title,
  int length,
  void Function(int) move,
) {
  final up = index > 0, down = index + 1 < length;
  return Semantics(
    label: 'Move $title',
    customSemanticsActions: {
      if (up)
        const CustomSemanticsAction(label: 'Move up'): () => move(index - 1),
      if (down)
        const CustomSemanticsAction(label: 'Move down'): () => move(index + 1),
    },
    child: CallbackShortcuts(
      bindings: {
        if (up)
          const SingleActivator(LogicalKeyboardKey.arrowUp): () =>
              move(index - 1),
        if (down)
          const SingleActivator(LogicalKeyboardKey.arrowDown): () =>
              move(index + 1),
      },
      child: Focus(
        child: ReorderableDragStartListener(
          index: index,
          child: SizedBox(
            width: 48,
            height: 64,
            child: Center(
              child: Container(
                width: 8,
                height: 8,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  color: c.colors.onSurfaceVariant,
                ),
              ),
            ),
          ),
        ),
      ),
    ),
  );
}

Widget _linkedPlaylists(BuildContext c, Luma l, QueueView q) {
  final links = q.linkedPlaylists;
  void move(int i, int to) {
    if (i == to) return;
    send(
      c,
      l.cmd.moveLinkedPlaylist(
        commandId: l.id,
        linkId: links[i].linkId,
        toIndex: to,
        expectedRevision: q.revision,
      ),
    );
  }

  return Column(
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      const SizedBox(height: LumaTokens.headingGap),
      _sectionHeading(c, 'Linked playlists'),
      Text('Play after the queue, before suggestions.', style: c.detail),
      if (links.isNotEmpty)
        ReorderableListView.builder(
          shrinkWrap: true,
          primary: false,
          physics: const NeverScrollableScrollPhysics(),
          buildDefaultDragHandles: false,
          itemCount: links.length,
          onReorderItem: move,
          itemBuilder: (ctx, i) {
            final link = links[i];
            return Row(
              key: ValueKey(link.linkId),
              children: [
                _dragDot(ctx, i, link.title, links.length, (to) => move(i, to)),
                SizedBox.square(
                  dimension: c.tokens.thumbnail,
                  child: link.artwork == null
                      ? const Icon(Icons.queue_music)
                      : l.art(link.artwork),
                ),
                SizedBox(width: c.tokens.spaceM),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text('Then: ${link.title}'),
                      if (link.trackCount != null)
                        Text('${link.trackCount} tracks', style: c.detail),
                    ],
                  ),
                ),
                action(
                  'Unlink ${link.title}',
                  Icons.link_off,
                  () => send(
                    c,
                    l.cmd.unlinkPlaylist(
                      commandId: l.id,
                      expectedRevision: q.revision,
                      linkId: link.linkId,
                    ),
                  ),
                ),
              ],
            );
          },
        ),
      TextButton.icon(
        icon: const Icon(Icons.link),
        label: const Text('Link a playlist'),
        onPressed: () => _sheet(
          c,
          Builder(
            builder: (sheet) => watch(
              l.api.library,
              (v) => _lazyRows(
                padding: _pagePadding(sheet),
                header: [
                  top(sheet, 'Link a playlist'),
                  if (v.playlists.isEmpty) const Text('No playlists yet'),
                ],
                count: v.playlists.length,
                row: (_, i) {
                  final p = v.playlists[i];
                  return ListTile(
                    title: Text(p.title),
                    onTap: () async {
                      if (await send(
                            sheet,
                            l.cmd.linkPlaylist(
                              commandId: l.id,
                              playlistId: p.playlistId,
                            ),
                          ) &&
                          sheet.mounted)
                        _finishedPicker(sheet, 'Playlist linked');
                    },
                  );
                },
              ),
            ),
          ),
        ),
      ),
    ],
  );
}
