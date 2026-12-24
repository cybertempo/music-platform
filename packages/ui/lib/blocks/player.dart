part of '../ui.dart';

Widget player(BuildContext c, Luma l) => watch(l.api.playback, (p) {
  final t = p.track;
  if (t == null) return const Center(child: Text('Choose a song to play'));
  return LayoutBuilder(
    builder: (c, d) {
      final w = (d.maxWidth - c.tokens.artInset).clamp(
        c.tokens.artInset,
        c.tokens.artLimit,
      );
      return Center(
        child: ConstrainedBox(
          constraints: BoxConstraints(maxWidth: c.tokens.playerWidth),
          child: ListView(
            padding: EdgeInsets.all(c.tokens.pageInset),
            children: [
              Row(
                mainAxisAlignment: MainAxisAlignment.center,
                children: [
                  watch(
                    l.api.outputs,
                    (o) => o.available.length < 2
                        ? const SizedBox.shrink()
                        : PopupMenuButton<String>(
                            tooltip: 'Output',
                            icon: Icon(Icons.headphones),
                            initialValue: o.selected,
                            onSelected: (id) => send(
                              c,
                              l.cmd.selectOutput(commandId: l.id, outputId: id),
                            ),
                            itemBuilder: (_) => [
                              for (final output in o.available)
                                PopupMenuItem(
                                  value: output.id,
                                  child: Text(output.name),
                                ),
                            ],
                          ),
                  ),
                  SizedBox(width: c.tokens.spaceS),
                  Flexible(child: Text(p.outputRouteName, style: c.detail)),
                  action(
                    'Song details',
                    Icons.info_outline,
                    () => _sheet(c, songDetails(l, t)),
                  ),
                  if (MediaQuery.sizeOf(c).width < c.tokens.desktop)
                    action(
                      'Lyrics',
                      Icons.lyrics_outlined,
                      () => _sheet(
                        c,
                        Column(
                          children: [
                            Padding(
                              padding: EdgeInsets.symmetric(
                                horizontal: c.tokens.spaceL,
                              ),
                              child: top(c, 'Lyrics', const CloseButton()),
                            ),
                            Expanded(child: l.block(Slot.lyrics)),
                          ],
                        ),
                      ),
                    ),
                ],
              ),
              c.gap,
              Center(child: l.parts.artwork(c, l, t, w)),
              c.gap,
              l.parts.meta(c, l, t, true),
              Text('${t.album.title} · ${t.sourceLabel}', style: c.detail),
              c.gap,
              if (_missingLocal(p))
                _localFileError(c, l)
              else if (p.errorCode != null || p.status == Status.error)
                Semantics(
                  liveRegion: true,
                  child: Text(
                    _failure(p),
                    style: TextStyle(color: c.colors.error),
                  ),
                ),
              l.parts.seekBar(c, l, p),
              l.parts.transport(c, l, p),
              c.gap,
              l.parts.volume(c, l, p),
              Wrap(
                alignment: WrapAlignment.spaceEvenly,
                children: [
                  action(
                    t.liked ? 'Unlike' : 'Like',
                    t.liked ? Icons.favorite : Icons.favorite_outline,
                    () => send(
                      c,
                      t.liked
                          ? l.cmd.unlike(commandId: l.id, trackId: t.trackId)
                          : l.cmd.like(commandId: l.id, trackId: t.trackId),
                    ),
                  ),
                  watch(l.api.downloads, (s) {
                    final saved = s.tiles.any(
                      (tile) => tile.items.any(
                        (i) =>
                            i.track.trackId == t.trackId && i.pinReasons.manual,
                      ),
                    );
                    if (saved && !l.supports(UiCapability.removeDownload))
                      return const Icon(
                        Icons.download_done,
                        semanticLabel: 'Downloaded',
                      );
                    return action(
                      saved ? 'Remove personal download' : 'Save offline',
                      saved ? Icons.download_done : Icons.download,
                      () => send(
                        c,
                        saved
                            ? l.cmd.unsave(commandId: l.id, trackId: t.trackId)
                            : l.cmd.save(commandId: l.id, trackId: t.trackId),
                      ),
                    );
                  }),
                  TextButton.icon(
                    onPressed: () => _open(c, Slot.queue),
                    icon: Icon(Icons.queue_music),
                    label: const Text('Queue'),
                  ),
                  _eqLink(
                    l,
                    TextButton.icon(
                      onPressed: () => _open(c, Slot.eq),
                      icon: Icon(Icons.equalizer),
                      label: const Text('Equalizer'),
                    ),
                  ),
                  TextButton(
                    onPressed: () => _open(c, Slot.workout),
                    child: _modeStatuses(
                      l,
                      t.trackId,
                      (states) => Text(
                        states.values.every((s) => s == 'Coming later')
                            ? 'Passages & workout · Coming later'
                            : 'Passages & workout',
                      ),
                    ),
                  ),
                ],
              ),
            ],
          ),
        ),
      );
    },
  );
});

bool _missingLocal(Playback p) =>
    p.errorCode == ErrorCode.not_found &&
    const {'On this device', 'Local'}.contains(p.track?.sourceLabel);
String _failure(Playback p) {
  if (_missingLocal(p)) return 'This file was moved or deleted.';
  final reason = p.track?.reason;
  if (p.errorCode == ErrorCode.unavailable &&
      reason != null &&
      reason.trim().isNotEmpty)
    return reason;
  return explain(p.errorCode ?? ErrorCode.internal);
}

void _retry(BuildContext c, Luma l, Playback p) => send(
  c,
  p.entryId != null
      ? l.cmd.play(commandId: l.id, entryId: p.entryId)
      : l.cmd.play(commandId: l.id, trackId: p.track!.trackId),
);
