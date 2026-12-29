part of '../ui.dart';

Widget queuePage(BuildContext c, Luma l) => watch(l.api.queue, (q) {
  final current = q.currentIndex;
  final first = (current + 1).clamp(0, q.entries.length);
  return _lazyRows(
    padding: _pagePadding(c),
    header: [
      top(c, 'Queue', settings: l),
      if (current >= 0 && current < q.entries.length)
        KeyedSubtree(
          key: ValueKey(q.entries[current].entryId),
          child: l.parts.queueRow(c, l, q, current),
        ),
      const SizedBox(height: LumaTokens.sectionGap),
      Row(
        children: [
          Expanded(child: _sectionHeading(c, 'Up next')),
          action(
            'Shuffle · ${_displayLabel(q.shuffle.name)}',
            Icons.shuffle,
            () => send(
              c,
              l.cmd.setShuffle(
                commandId: l.id,
                expectedRevision: q.revision,
                mode: Shuffle.values[(q.shuffle.index + 1) % 3],
              ),
            ),
            color: q.shuffle != Shuffle.off ? c.colors.primary : null,
          ),
          action(
            'Repeat · ${_displayLabel(q.repeat.mode.name)}',
            q.repeat.mode == RepeatMode.one ? Icons.repeat_one : Icons.repeat,
            () => send(
              c,
              l.cmd.setRepeat(
                commandId: l.id,
                expectedRevision: q.revision,
                repeat: (
                  mode: switch (q.repeat.mode) {
                    RepeatMode.off => RepeatMode.all,
                    RepeatMode.all => RepeatMode.one,
                    _ => RepeatMode.off,
                  },
                  count: null,
                ),
              ),
            ),
            color: q.repeat.mode != RepeatMode.off ? c.colors.primary : null,
          ),
        ],
      ),
      if (l.supports(UiCapability.clearRadio))
        TextButton(
          onPressed: () => send(
            c,
            l.cmd.clearAutoplay(commandId: l.id, expectedRevision: q.revision),
          ),
          child: const Text('Clear radio'),
        ),

      if (current + 1 >= q.entries.length) const Text('Nothing queued'),
    ],
    count: q.entries.length - first,
    row: (c, index) {
      final i = index + first;
      return KeyedSubtree(
        key: ValueKey(q.entries[i].entryId),
        child: l.parts.queueRow(c, l, q, i),
      );
    },
    footer: [const Divider(), l.parts.endControl(c, l, q)],
  );
});
