part of '../ui.dart';

void _moveBy(BuildContext c, Luma l, String id, int delta) {
  final q = l.api.queue.current;
  final i = q.entries.indexWhere((e) => e.entryId == id);
  final to = i + delta;
  if (i < 0 ||
      i <= q.currentIndex ||
      to <= q.currentIndex ||
      to >= q.entries.length)
    return;
  send(
    c,
    l.cmd.move(
      commandId: l.id,
      entryId: id,
      toIndex: to,
      expectedRevision: q.revision,
    ),
  );
}

Widget _queueRow(BuildContext c, Luma l, QueueView q, int i) {
  final e = q.entries[i], t = e.track;
  final pos = i - q.currentIndex - 1;
  final current = pos < 0;
  final hint = current
      ? 'Now playing'
      : e.pinned
      ? 'Pinned'
      : switch (e.origin) {
          Origin.radio => 'Suggested',
          Origin.linked => 'Linked',
          Origin.fallback => 'Fallback playlist',
          Origin.manual => null,
        };
  void move(int d) => _moveBy(c, l, e.entryId, d);
  final title = 'Move ${t.title}';
  final muted = c.colors.onSurfaceVariant;
  final up = pos > 0, down = i + 1 < q.entries.length;
  final handle = Semantics(
    label: title,
    button: true,
    customSemanticsActions: {
      if (up) const CustomSemanticsAction(label: 'Move up'): () => move(-1),
      if (down) const CustomSemanticsAction(label: 'Move down'): () => move(1),
    },
    child: CallbackShortcuts(
      bindings: {
        if (up)
          const SingleActivator(LogicalKeyboardKey.arrowUp): () => move(-1),
        if (down)
          const SingleActivator(LogicalKeyboardKey.arrowDown): () => move(1),
      },
      child: ReorderableDragStartListener(
        index: pos,
        child: Focus(
          child: Center(
            child: DecoratedBox(
              decoration: BoxDecoration(shape: BoxShape.circle, color: muted),
              child: const SizedBox.square(dimension: 8),
            ),
          ),
        ),
      ),
    ),
  );
  final detail = [
    ?t.romanizedTitle,
    ...t.artists.map((a) => a.name),
  ].join(' · ');
  final radius = BorderRadius.circular(c.tokens.radiusL);
  return Material(
    color: c.colors.surfaceContainer,
    borderRadius: radius,
    clipBehavior: Clip.antiAlias,
    child: Stack(
      children: [
        Padding(
          padding: const EdgeInsets.only(left: 48),
          child: ConstrainedBox(
            constraints: const BoxConstraints(minHeight: LumaTokens.rowHeight),
            child: Row(
              children: [
                Expanded(
                  child: InkWell(
                    onTap: () => send(
                      c,
                      l.cmd.play(commandId: l.id, entryId: e.entryId),
                    ),
                    child: ConstrainedBox(
                      constraints: const BoxConstraints(
                        minHeight: LumaTokens.rowHeight,
                      ),
                      child: Row(
                        children: [
                          l.parts.artwork(c, l, t, c.tokens.thumbnail),
                          SizedBox(width: c.tokens.spaceM),
                          Expanded(
                            child: Column(
                              mainAxisSize: MainAxisSize.min,
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  t.title,
                                  maxLines: c.large ? 2 : 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontWeight: FontWeight.w800,
                                    color: current ? c.colors.primary : null,
                                  ),
                                ),
                                Text(
                                  detail,
                                  style: c.detail,
                                  maxLines: c.large ? 2 : 1,
                                  overflow: TextOverflow.ellipsis,
                                ),
                                if (hint != null)
                                  Text(
                                    hint,
                                    style: c.detail.copyWith(
                                      color: current ? c.colors.primary : muted,
                                    ),
                                  ),
                              ],
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
                Builder(
                  builder: (anchor) => IconButton(
                    tooltip: 'More options for ${t.title}',
                    icon: const Icon(Icons.more_vert),
                    onPressed: () => _queueOptions(anchor, l, e),
                  ),
                ),
              ],
            ),
          ),
        ),
        if (!current)
          Positioned(left: 0, top: 0, bottom: 0, width: 48, child: handle),
      ],
    ),
  );
}

enum _QueueAction { next, like, block, pin, details, remove }

typedef _QueueOption = ({
  _QueueAction action,
  String name,
  IconData icon,
  String? hint,
});

List<_QueueOption> _queueOptionsFor(QueueView q, Entry e) {
  final t = e.track;
  _QueueOption option(
    _QueueAction action,
    String name,
    IconData icon, [
    String? hint,
  ]) => (action: action, name: name, icon: icon, hint: hint);
  return [
    if (q.entries.indexWhere((v) => v.entryId == e.entryId) >
        q.currentIndex + 1)
      option(_QueueAction.next, 'Play next', Icons.playlist_play),
    option(
      _QueueAction.like,
      t.liked ? 'Unlike' : 'Like',
      t.liked ? Icons.favorite : Icons.favorite_border,
    ),
    option(_QueueAction.block, "Don't recommend", Icons.not_interested),
    option(
      _QueueAction.pin,
      e.pinned ? 'Unpin' : 'Pin',
      Icons.push_pin_outlined,
      e.pinned ? null : 'Stays when suggestions change',
    ),
    option(_QueueAction.details, 'Song details', Icons.info_outline),
    option(
      _QueueAction.remove,
      'Remove from queue',
      Icons.remove_circle_outline,
    ),
  ];
}

Future<void> _queueOptions(BuildContext c, Luma l, Entry entry) async {
  final id = entry.entryId;
  final t = entry.track;
  final host = Scaffold.of(c).context;
  final items = _queueOptionsFor(l.api.queue.current, entry);
  final heading = Text(t.title, style: c.headline);
  Widget tile(_QueueOption item, [VoidCallback? tap]) => ListTile(
    contentPadding: const EdgeInsets.symmetric(horizontal: 20),
    leading: Icon(item.icon),
    title: Text(item.name),
    subtitle: item.hint == null ? null : Text(item.hint!),
    onTap: tap,
  );
  final _QueueAction? choice;
  if (MediaQuery.sizeOf(c).width >= c.tokens.desktop) {
    final box = c.findRenderObject()! as RenderBox;
    final overlay =
        Navigator.of(c).overlay!.context.findRenderObject()! as RenderBox;
    choice = await showMenu<_QueueAction>(
      context: c,
      position: RelativeRect.fromRect(
        box.localToGlobal(Offset.zero, ancestor: overlay) & box.size,
        Offset.zero & overlay.size,
      ),
      items: [
        PopupMenuItem(enabled: false, child: heading),
        for (final item in items)
          PopupMenuItem(
            value: item.action,
            padding: EdgeInsets.zero,
            child: tile(item),
          ),
      ],
    );
  } else {
    choice = await showModalBottomSheet<_QueueAction>(
      context: c,
      showDragHandle: true,
      isScrollControlled: true,
      useSafeArea: true,
      builder: (ctx) => SafeArea(
        child: ListView(
          shrinkWrap: true,
          children: [
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 20),
              child: heading,
            ),
            for (final item in items)
              tile(item, () => Navigator.pop(ctx, item.action)),
          ],
        ),
      ),
    );
  }
  if (choice == null || !host.mounted) return;
  final q = l.api.queue.current;
  final i = q.entries.indexWhere((e) => e.entryId == id);
  if (i < 0) return;
  final e = q.entries[i];
  final rev = q.revision;
  switch (choice) {
    case _QueueAction.next:
      if (i > q.currentIndex + 1) _moveBy(host, l, id, q.currentIndex + 1 - i);
    case _QueueAction.like:
      send(
        host,
        e.track.liked
            ? l.cmd.unlike(commandId: l.id, trackId: t.trackId)
            : l.cmd.like(commandId: l.id, trackId: t.trackId),
      );
    case _QueueAction.block:
      if (await send(
            host,
            l.cmd.blockTrack(commandId: l.id, trackId: t.trackId),
          ) &&
          host.mounted)
        notice(host, "Won't be suggested again");
    case _QueueAction.pin:
      send(
        host,
        l.cmd.pinEntry(
          commandId: l.id,
          entryId: id,
          expectedRevision: rev,
          on: !e.pinned,
        ),
      );
    case _QueueAction.details:
      _sheet(host, songDetails(l, t));
    case _QueueAction.remove:
      send(
        host,
        l.cmd.remove(commandId: l.id, entryId: id, expectedRevision: rev),
      );
  }
}
