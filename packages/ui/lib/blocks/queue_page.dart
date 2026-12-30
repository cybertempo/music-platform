part of '../ui.dart';

Widget queuePage(BuildContext c, Luma l) => _QueueList(l);

class _QueueList extends StatefulWidget {
  const _QueueList(this.l);
  final Luma l;
  @override
  State<_QueueList> createState() => _QueueListState();
}

class _QueueListState extends State<_QueueList> {
  Luma get l => widget.l;
  // Hold the geometry stable only while the pointer is dragging.
  QueueView? drag;
  int from = 0;
  ({String id, int to})? pending;

  VoidCallback? cancelTimeout, cancelRevision;
  int generation = 0;
  void clearPending() {
    generation++;
    cancelTimeout?.call();
    cancelRevision?.call();
    cancelTimeout = null;
    cancelRevision = null;
    pending = null;
  }

  @override
  void dispose() {
    clearPending();
    super.dispose();
  }

  void drop(int position) async {
    final original = drag;
    if (original == null) return;
    setState(() => drag = null);

    if (position == from) return;
    final id = original.entries[original.currentIndex + 1 + from].entryId;
    final q = l.api.queue.current;
    final old = q.entries.indexWhere((e) => e.entryId == id);
    if (old <= q.currentIndex || old < 0) return;
    // Translate the gap the listener saw into the latest queue. Both
    // coordinates exclude the dragged entry, including for downward moves.
    final source = original.currentIndex + 1 + from;
    final gap = original.currentIndex + 1 + position;
    int locate(int index) {
      if (index >= source) index++;
      if (index < 0 || index >= original.entries.length) return -1;
      final neighbour = original.entries[index].entryId;
      final found = q.entries.indexWhere((entry) => entry.entryId == neighbour);
      return found > old ? found - 1 : found;
    }

    final above = locate(gap - 1);
    final below = above < 0 ? locate(gap) : -1;
    if (above < 0 && below < 0) return;
    final to = (above >= 0 ? above + 1 : below).clamp(
      q.currentIndex + 1,
      q.entries.length - 1,
    );
    if (to == old) return;
    pending = (id: id, to: to);
    final token = ++generation;
    void finish() {
      if (mounted && token == generation) setState(clearPending);
    }

    cancelTimeout = Stream<int>.periodic(
      const Duration(seconds: 2),
      (i) => i,
    ).take(1).listen((_) => finish()).cancel;
    final accepted = await send(
      context,
      l.cmd.move(
        commandId: l.id,
        entryId: id,
        expectedRevision: q.revision,
        toIndex: to,
      ),
    );
    if (!mounted || generation != token) return;
    // The command reply and the queue event can arrive in either order.
    if (!accepted || l.api.queue.current.revision > q.revision) {
      finish();
    } else {
      cancelRevision = l.api.queue.changes
          .where((v) => v.revision > q.revision)
          .take(1)
          .listen((_) => finish())
          .cancel;
    }
  }

  @override
  Widget build(BuildContext c) => watch(l.api.queue, (live) {
    final q = drag ?? live;
    final move = pending;
    final old = move == null
        ? -1
        : q.entries.indexWhere((e) => e.entryId == move.id);
    int displayed(int i) {
      if (move == null ||
          old <= q.currentIndex ||
          old < 0 ||
          move.to >= q.entries.length ||
          move.to <= q.currentIndex)
        return i;
      if (i == move.to) return old;
      if (old <= i && i < move.to) return i + 1;
      if (move.to < i && i <= old) return i - 1;
      return i;
    }

    final paused =
        l.supports(UiCapability.queuePoints) &&
        q.point != null &&
        (q.repeat.mode == RepeatMode.one || q.repeat.mode == RepeatMode.count);
    final current = q.currentIndex;
    final first = (current + 1).clamp(0, q.entries.length);
    return Listener(
      onPointerCancel: (_) {
        if (drag != null) setState(() => drag = null);
      },
      child: CustomScrollView(
        slivers: [
          SliverPadding(
            padding: _pagePadding(c),
            sliver: SliverMainAxisGroup(
              slivers: [
                SliverList.list(
                  children: [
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
                          color: q.shuffle != Shuffle.off
                              ? c.colors.primary
                              : null,
                        ),
                        action(
                          'Repeat · ${_displayLabel(q.repeat.mode.name)}',
                          q.repeat.mode == RepeatMode.one
                              ? Icons.repeat_one
                              : Icons.repeat,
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
                          color: q.repeat.mode != RepeatMode.off
                              ? c.colors.primary
                              : null,
                        ),
                      ],
                    ),
                    if (paused)
                      Text(
                        'Repeat ${q.repeat.mode == RepeatMode.one ? "one" : "×${q.repeat.count}"} · Paused',
                        style: c.detail,
                      ),
                    if (l.supports(UiCapability.clearRadio))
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

                    if (current + 1 >= q.entries.length)
                      const Text('Nothing queued'),
                  ],
                ),
                SliverReorderableList(
                  itemCount: q.entries.length - first,
                  onReorderStart: (index) {
                    HapticFeedback.lightImpact();
                    setState(() {
                      drag = q;
                      from = index;
                    });
                  },
                  // Unlike onReorderItem, this fires even if dropped at the same spot.
                  onReorderEnd: (index) {
                    HapticFeedback.lightImpact();
                    if (index == from || index == from + 1)
                      setState(() => drag = null);
                  },
                  onReorderItem: (_, to) => drop(to),
                  proxyDecorator: (child, index, animation) => AnimatedBuilder(
                    animation: animation,
                    builder: (_, child) => Material(
                      color: Colors.transparent,
                      elevation: animation.value * 6,
                      borderRadius: BorderRadius.circular(c.tokens.radiusL),
                      child: child,
                    ),
                    child: child,
                  ),
                  itemBuilder: (c, index) {
                    final i = displayed(index + first);
                    return Padding(
                      key: ValueKey(q.entries[i].entryId),
                      padding: EdgeInsets.only(bottom: c.tokens.spaceS),
                      child: IgnorePointer(
                        ignoring: pending != null,
                        child: l.parts.queueRow(c, l, q, i),
                      ),
                    );
                  },
                ),
                SliverList.list(
                  children: [
                    if (l.supports(UiCapability.linkedPlaylists))
                      l.parts.linkedPlaylists(c, l, q),
                    const Divider(),
                    l.parts.endControl(c, l, q),
                  ],
                ),
              ],
            ),
          ),
        ],
      ),
    );
  });
}
