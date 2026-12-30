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

Widget _queueRow(BuildContext _, Luma l, QueueView q, int i) => Builder(
  builder: (c) {
    final e = q.entries[i], t = e.track;
    final pos = i - q.currentIndex - 1;
    final current = pos < 0;
    final point = l.supports(UiCapability.queuePoints) ? q.point : null;
    final marked = point != null && point.entryId == e.entryId;
    final looping =
        point?.kind == QueuePointKind.loopTo &&
        i <= q.entries.indexWhere((v) => v.entryId == point?.entryId);
    void menu() => l.parts.songMenu(c, l, t, entry: e);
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
        if (down)
          const CustomSemanticsAction(label: 'Move down'): () => move(1),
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
      color: looping
          ? Color.alphaBlend(
              c.colors.primary.withValues(alpha: .09),
              c.colors.surfaceContainer,
            )
          : c.colors.surfaceContainer,
      borderRadius: radius,
      clipBehavior: Clip.antiAlias,
      child: Stack(
        children: [
          Padding(
            padding: const EdgeInsets.only(left: 48),
            child: ConstrainedBox(
              constraints: const BoxConstraints(
                minHeight: LumaTokens.rowHeight,
              ),
              child: Row(
                children: [
                  Expanded(
                    child: InkWell(
                      onLongPress: menu,
                      onSecondaryTap: menu,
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
                                  if (marked)
                                    InkWell(
                                      onTap: () => _setPoint(c, l, e, null),
                                      child: Text(
                                        point.kind == QueuePointKind.stopAfter
                                            ? 'Stops here'
                                            : 'Loops to here',
                                        style: c.detail.copyWith(
                                          color: c.colors.primary,
                                        ),
                                      ),
                                    )
                                  else if (hint != null)
                                    Text(
                                      hint,
                                      style: c.detail.copyWith(
                                        color: current
                                            ? c.colors.primary
                                            : muted,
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
                  if (t.liked) _heart(c),
                  _moreSong(l, t, entry: e),
                ],
              ),
            ),
          ),
          if (marked)
            Positioned(
              left: 0,
              right: 0,
              bottom: 0,
              child: Container(height: 2, color: c.colors.primary),
            ),
          if (!current)
            Positioned(left: 0, top: 0, bottom: 0, width: 48, child: handle),
        ],
      ),
    );
  },
);

void _setPoint(BuildContext c, Luma l, Entry entry, QueuePointKind? kind) {
  final q = l.api.queue.current;
  final index = q.entries.indexWhere((v) => v.entryId == entry.entryId);
  if (index < 0 || index < q.currentIndex) return;
  if (kind == null && q.point?.entryId != entry.entryId) return;
  send(
    c,
    l.cmd.setQueuePoint(
      commandId: l.id,
      expectedRevision: q.revision,
      point: kind == null ? null : (entryId: entry.entryId, kind: kind),
    ),
  );
}

List<_Option> _queueOptionsFor(BuildContext c, Luma l, Entry e) {
  final q = l.api.queue.current;
  final index = q.entries.indexWhere((v) => v.entryId == e.entryId);
  final point = q.point?.entryId == e.entryId ? q.point?.kind : null;
  final stop = point == QueuePointKind.stopAfter,
      loop = point == QueuePointKind.loopTo;
  return [
    if (index > q.currentIndex + 1)
      _Option('Play next', Icons.playlist_play, () {
        final live = l.api.queue.current;
        final i = live.entries.indexWhere((v) => v.entryId == e.entryId);
        if (i > live.currentIndex + 1)
          _confirm(
            c,
            l.cmd.move(
              commandId: l.id,
              entryId: e.entryId,
              toIndex: live.currentIndex + 1,
              expectedRevision: live.revision,
            ),
            'Plays next',
          );
      }),
    if (l.supports(UiCapability.queuePoints)) ...[
      _Option(
        'Add after this…',
        Icons.playlist_add,
        () => _sheet(c, _QueuePicker(l, e.entryId)),
      ),
      if (index >= q.currentIndex) ...[
        _Option(
          stop ? "Don't stop here" : "Stop after this song",
          Icons.stop_circle_outlined,
          () => _setPoint(c, l, e, stop ? null : QueuePointKind.stopAfter),
        ),
        _Option(
          loop ? 'Stop looping' : 'Loop up to this song',
          Icons.repeat,
          () => _setPoint(c, l, e, loop ? null : QueuePointKind.loopTo),
          'Plays the queue from the top to here, again and again',
        ),
      ],
    ],
  ];
}
