part of '../ui.dart';

Widget searchPage(BuildContext c, Luma l) => Padding(
  padding: const EdgeInsets.all(16),
  child: Column(
    children: [
      top(c, 'Search'),
      gap,
      TextFormField(
        initialValue: l.api.search.current.query,
        decoration: const InputDecoration(
          prefixIcon: Icon(Icons.search),
          hintText: 'Songs, artists or albums',
          border: OutlineInputBorder(
            borderRadius: BorderRadius.all(Radius.circular(26)),
          ),
        ),
        onChanged: (q) => send(c, l.cmd.search(commandId: l.id, query: q)),
      ),
      gap,
      Expanded(
        child: watch(l.api.search, (s) {
          if (s.loading)
            return const Center(
              child: CircularProgressIndicator(semanticsLabel: 'Searching'),
            );
          return ListView(
            children: [
              for (final src in s.sources)
                if (!src.browsingUp)
                  Text('${src.source} · ${src.message}', style: c.detail),
              Text(
                s.query.isEmpty
                    ? 'Explore recordings'
                    : '${s.items.length} recordings',
                style: c.detail,
              ),
              if (s.items.isEmpty)
                const Padding(
                  padding: EdgeInsets.all(20),
                  child: Text('No matches. Try another spelling.'),
                ),
              for (final group in s.items)
                if (group.isNotEmpty) _group(c, l, group),
              if (s.hasMore)
                TextButton(
                  onPressed: () => send(c, l.cmd.loadMore(commandId: l.id)),
                  child: const Text('Load more'),
                ),
            ],
          );
        }),
      ),
    ],
  ),
);
Widget _group(BuildContext c, Luma l, List<TrackView> group) {
  Widget version(TrackView t) => songRow(
    c,
    l,
    t,
    extra: t.reason ?? '${t.sourceLabel} · ${t.versionLabel}',
    onTap: t.availability == Availability.unavailable
        ? null
        : () => send(c, l.cmd.play(commandId: l.id, trackId: t.trackId)),
    trailing: action(
      'Play next · ${t.title}',
      Icons.playlist_play,
      () => send(
        c,
        l.cmd.playNext(
          commandId: l.id,
          trackId: t.trackId,
          expectedRevision: l.api.queue.current.revision,
        ),
      ),
    ),
  );
  return group.length == 1
      ? version(group.first)
      : Container(
          margin: const EdgeInsets.symmetric(vertical: 8),
          decoration: BoxDecoration(
            color: c.colors.surfaceContainer,
            borderRadius: BorderRadius.circular(16),
          ),
          padding: const EdgeInsets.symmetric(horizontal: 10),
          child: Column(children: [for (final v in group) version(v)]),
        );
}

Widget queuePage(BuildContext c, Luma l) => watch(l.api.queue, (q) {
  final current = q.currentIndex;
  Widget item(int i) {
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
          : e.origin.name,
      trailing: i == current
          ? Icon(Icons.graphic_eq, color: c.colors.primary)
          : PopupMenuButton<String>(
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
                PopupMenuItem(
                  value: 'pin',
                  child: Text(e.pinned ? 'Unpin' : 'Pin'),
                ),
                if (i > current + 1)
                  const PopupMenuItem(value: 'up', child: Text('Move up')),
                if (i + 1 < q.entries.length)
                  const PopupMenuItem(value: 'down', child: Text('Move down')),
                const PopupMenuItem(value: 'remove', child: Text('Remove')),
              ],
            ),
    );
  }

  return ListView(
    padding: const EdgeInsets.all(16),
    children: [
      top(c, 'Queue'),
      gap,
      if (current >= 0 && current < q.entries.length) item(current),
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
      for (int i = current + 1; i < q.entries.length; i++) item(i),
      const Divider(),
      SwitchListTile(
        contentPadding: EdgeInsets.zero,
        title: const Text('Continue radio'),
        value: q.endBehaviour == EndBehaviour.continueRadio,
        onChanged: (v) => send(
          c,
          l.cmd.setEndBehaviour(
            commandId: l.id,
            expectedRevision: q.revision,
            behaviour: v ? EndBehaviour.continueRadio : EndBehaviour.stop,
          ),
        ),
      ),
      Text('Recommendation controls · Coming later', style: c.detail),
    ],
  );
});
