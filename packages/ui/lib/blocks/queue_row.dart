part of '../ui.dart';

Widget _queueRow(BuildContext c, Luma l, QueueView q, int i) {
  final current = q.currentIndex;
  final e = q.entries[i];
  final t = e.track;
  return songRow(
    c,
    l,
    t,
    onTap: () => send(c, l.cmd.play(commandId: l.id, entryId: e.entryId)),
    extra: i == current
        ? 'Now playing'
        : e.pinned
        ? 'Pinned'
        : switch (e.origin) {
            Origin.manual => 'Added by you',
            Origin.radio => 'Suggested',
            Origin.linked => 'Linked',
            Origin.fallback => 'Fallback playlist',
          },
    trailing: PopupMenuButton<String>(
      tooltip: 'Edit ${t.title}',
      onSelected: (a) {
        send(
          c,
          a == 'pin'
              ? l.cmd.pinEntry(
                  commandId: l.id,
                  expectedRevision: q.revision,
                  entryId: e.entryId,
                  on: !e.pinned,
                )
              : a == 'remove'
              ? l.cmd.remove(
                  commandId: l.id,
                  expectedRevision: q.revision,
                  entryId: e.entryId,
                )
              : l.cmd.move(
                  commandId: l.id,
                  expectedRevision: q.revision,
                  entryId: e.entryId,
                  toIndex: i + (a == 'up' ? -1 : 1),
                ),
        );
      },
      itemBuilder: (_) => [
        PopupMenuItem(value: 'pin', child: Text(e.pinned ? 'Unpin' : 'Pin')),
        if (i > current + 1)
          const PopupMenuItem(value: 'up', child: Text('Move up')),
        if (i + 1 < q.entries.length)
          const PopupMenuItem(value: 'down', child: Text('Move down')),
        const PopupMenuItem(value: 'remove', child: Text('Remove')),
      ],
    ),
  );
}
