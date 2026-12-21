part of '../ui.dart';

Widget queuePage(BuildContext c, Luma l) => watch(l.api.queue, (q) {
  final current = q.currentIndex;
  return ListView(
    padding: EdgeInsets.all(c.tokens.spaceL),
    children: [
      top(c, 'Queue'),
      c.gap,
      if (current >= 0 && current < q.entries.length)
        l.parts.queueRow(c, l, q, current),
      Wrap(
        children: [
          action(
            'Shuffle · ${q.shuffle.name}',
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
            'Repeat · ${q.repeat.mode.name}',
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
          TextButton(
            onPressed: () => send(
              c,
              l.cmd.clearAutoplay(
                commandId: l.id,
                expectedRevision: q.revision,
              ),
            ),
            child: const Text('Clear radio'),
          ),
        ],
      ),
      const Divider(),
      Text('Up next', style: c.headline),
      if (current + 1 >= q.entries.length) const Text('Nothing queued'),
      for (int i = current + 1; i < q.entries.length; i++)
        l.parts.queueRow(c, l, q, i),
      const Divider(),
      l.parts.endControl(c, l, q),
      Text('Recommendation controls · Coming later', style: c.detail),
    ],
  );
});
