part of '../ui.dart';

typedef _SongAction = ({
  String name,
  IconData icon,
  bool on,
  VoidCallback? tap,
});

Widget _phonePlayer(
  BuildContext c,
  Luma l,
  Playback p,
  TrackView t,
) => _withLyrics(
  l,
  (lyrics) => watch(
    l.api.downloads,
    (downloads) => watch(
      l.api.tuning,
      (tuning) => watch(
        l.api.eq,
        (eq) => watch(l.api.playbackModes, (m) {
          final saved = downloads.tiles.any(
            (tile) => tile.items.any(
              (i) => i.track.trackId == t.trackId && i.pinReasons.manual,
            ),
          );
          final actions = <_SongAction>[
            (
              name: saved ? 'Downloaded' : 'Save offline',
              icon: saved ? Icons.download_done : Icons.download,
              on: saved,
              tap: saved && !l.supports(UiCapability.removeDownload)
                  ? null
                  : () => send(
                      c,
                      saved
                          ? l.cmd.unsave(commandId: l.id, trackId: t.trackId)
                          : l.cmd.save(commandId: l.id, trackId: t.trackId),
                    ),
            ),
            if (lyrics?.on == true)
              (
                name: 'Lyrics',
                icon: Icons.lyrics_outlined,
                on: false,
                tap: () => _sheet(c, _phoneLyrics(l)),
              ),
            if (_hasEq(m.effects) || l.supports(UiCapability.headphoneTuning))
              (
                name: 'Equalizer',
                icon: Icons.tune,
                on:
                    (tuning.enabled && tuning.current != null) ||
                    (_hasEq(m.effects) && eq.enabled && !eq.bypass),
                tap: () => _open(c, Slot.eq),
              ),
            (
              name: 'Queue',
              icon: Icons.queue_music,
              on: false,
              tap: () => _open(c, Slot.queue),
            ),
          ];
          return _songLayout(c, l, p, t, actions);
        }),
      ),
    ),
  ),
);

void _songMenu(BuildContext c, Luma l, TrackView t, List<_SongAction> actions) {
  final options = <_SongAction>[
    ...actions,
    (
      name: 'Song details',
      icon: Icons.info_outline,
      on: false,
      tap: () => _sheet(c, songDetails(l, t)),
    ),
    if (t.album.albumId case final id? when id.isNotEmpty)
      (
        name: 'Go to album · ${t.album.title}',
        icon: Icons.album_outlined,
        on: false,
        tap: () => _openResult(c, l, (
          id: id,
          kind: MediaKind.album,
          title: t.album.title,
          subtitle: '',
          romanizedTitle: null,
          track: null,
          artwork: t.artwork,
        )),
      ),
    for (final a in t.artists)
      if (a.artistId.isNotEmpty)
        (
          name: 'Go to artist · ${a.name}',
          icon: Icons.person_outline,
          on: false,
          tap: () => _openResult(c, l, (
            id: a.artistId,
            kind: MediaKind.artist,
            title: a.name,
            subtitle: '',
            romanizedTitle: a.romanizedName,
            track: null,
            artwork: null,
          )),
        ),
  ];
  showModalBottomSheet<void>(
    context: c,
    showDragHandle: true,
    builder: (ctx) => SafeArea(
      child: ListView(
        shrinkWrap: true,
        children: [
          for (final a in options)
            ListTile(
              contentPadding: const EdgeInsets.symmetric(horizontal: 20),
              leading: Icon(a.icon, color: a.on ? c.colors.primary : null),
              title: Text(a.name),
              enabled: a.tap != null,
              onTap: () {
                Navigator.pop(ctx);
                a.tap?.call();
              },
            ),
        ],
      ),
    ),
  );
}

void _outputSheet(BuildContext c, Luma l) => showModalBottomSheet<void>(
  context: c,
  showDragHandle: true,
  builder: (ctx) => SafeArea(
    child: watch(
      l.api.outputs,
      (o) => ListView(
        shrinkWrap: true,
        padding: const EdgeInsets.symmetric(horizontal: 20),
        children: [
          for (final out in o.available)
            ListTile(
              title: Text(out.name),
              selected: out.id == o.selected,
              leading: Icon(Icons.speaker),
              onTap: o.selected == out.id
                  ? null
                  : () => send(
                      ctx,
                      l.cmd.selectOutput(commandId: l.id, outputId: out.id),
                    ),
            ),
          watch(l.api.playback, (now) => l.parts.volume(ctx, l, now)),
        ],
      ),
    ),
  ),
);
Widget _songLayout(
  BuildContext c,
  Luma l,
  Playback p,
  TrackView t,
  List<_SongAction> actions,
) {
  final scale = MediaQuery.textScalerOf(c).scale(14) / 14;
  final error = p.errorCode != null || p.status == Status.error;
  Widget bar(List<Widget> children) => Padding(
    padding: const EdgeInsets.symmetric(horizontal: 10),
    child: Row(
      mainAxisAlignment: MainAxisAlignment.spaceBetween,
      children: children,
    ),
  );
  Widget key(String label, IconData icon, double size, VoidCallback tap) =>
      IconButton(
        tooltip: label,
        iconSize: size,
        color: c.colors.onSurface,
        padding: EdgeInsets.zero,
        onPressed: tap,
        icon: Icon(icon),
      );
  final head = watch(l.api.moment, (moment) {
    final showEntry = moment.status == MomentStatus.off;
    final chip =
        moment.status == MomentStatus.on ||
        moment.status == MomentStatus.starting;
    return watch(l.api.dataSaver, (d) {
      final saving = d.available && d.active;
      return Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          SizedBox(
            height: 52,
            child: bar([
              key('Back', Icons.keyboard_arrow_down, 28, () => _back(c)),
              if (saving)
                _dataSaverIcon(c, l)
              else if (showEntry)
                const SizedBox(width: 48),
              Expanded(
                child: InkWell(
                  onTap: () => _outputSheet(c, l),
                  child: Center(
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        if (scale <= 1.2)
                          Text(
                            'Playing on',
                            style: c.detail.copyWith(
                              fontSize: 12,
                              height: 1.25,
                            ),
                          ),
                        Text(
                          p.outputRouteName,
                          style: const TextStyle(
                            fontSize: 14,
                            height: 1.3,
                            fontWeight: FontWeight.bold,
                          ),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                        ),
                      ],
                    ),
                  ),
                ),
              ),
              if (showEntry)
                _momentControl(c, l)
              else if (saving)
                const SizedBox(width: 48),
              action(
                'More options',
                Icons.more_vert,
                () => _songMenu(c, l, t, actions),
              ),
            ]),
          ),
          if (chip) Center(child: _momentControl(c, l)),
        ],
      );
    });
  });
  final meta = Padding(
    padding: const EdgeInsets.only(left: 20, right: 10),
    child: Row(
      children: [
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(
                t.title,
                style: const TextStyle(
                  fontSize: 22,
                  height: 1.23,
                  fontWeight: FontWeight.w800,
                ),
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
              ),
              if (t.romanizedTitle case final roman?)
                Text(
                  roman,
                  style: c.detail.copyWith(color: c.colors.primary),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              const SizedBox(height: 4),
              if (_missingLocal(p))
                _localFileError(c, l)
              else if (error)
                Semantics(
                  liveRegion: true,
                  child: Text(
                    _failure(p),
                    style: TextStyle(color: c.colors.error),
                  ),
                )
              else
                Text(
                  t.artists.map((a) => a.name).join(', '),
                  style: c.detail.copyWith(fontSize: 14, height: 1.4),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
            ],
          ),
        ),
        action(
          t.liked ? 'Unlike' : 'Like',
          t.liked ? Icons.favorite : Icons.favorite_outline,
          () => send(
            c,
            t.liked
                ? l.cmd.unlike(commandId: l.id, trackId: t.trackId)
                : l.cmd.like(commandId: l.id, trackId: t.trackId),
          ),
          color: t.liked ? c.colors.primary : c.colors.onSurface,
        ),
      ],
    ),
  );
  final seek = Padding(
    padding: const EdgeInsets.fromLTRB(20, 12, 20, 4),
    child: SliderTheme(
      data: SliderTheme.of(c).copyWith(
        padding: const EdgeInsets.symmetric(vertical: 17),
        trackHeight: 4,
        trackShape: const RoundedRectSliderTrackShape(),
        thumbShape: const RoundSliderThumbShape(enabledThumbRadius: 7),
      ),
      child: l.parts.seekBar(c, l, p),
    ),
  );
  final controls = bar([
    key(
      'Back ten seconds',
      Icons.replay_10,
      26,
      () => send(c, l.cmd.seekBy(commandId: l.id, ms: -10000)),
    ),
    key(
      'Previous',
      Icons.skip_previous_rounded,
      38,
      () => send(c, l.cmd.previous(commandId: l.id)),
    ),
    SizedBox.square(
      dimension: 68,
      child: IconButtonTheme(
        data: IconButtonThemeData(
          style: IconButton.styleFrom(iconSize: 38, padding: EdgeInsets.zero),
        ),
        child: error
            ? IconButton.filled(
                tooltip: 'Retry',
                onPressed: () => _retry(c, l, p),
                icon: Icon(Icons.refresh),
              )
            : l.parts.playButton(c, l, p),
      ),
    ),
    key(
      'Next',
      Icons.skip_next_rounded,
      38,
      () => send(c, l.cmd.next(commandId: l.id)),
    ),
    key(
      'Forward ten seconds',
      Icons.forward_10,
      26,
      () => send(c, l.cmd.seekBy(commandId: l.id, ms: 10000)),
    ),
  ]);
  final bottom = bar([
    for (final a in actions)
      IconButton(
        tooltip: a.name,
        onPressed: a.tap,
        icon: Icon(a.icon, color: a.on ? c.colors.primary : c.colors.onSurface),
      ),
  ]);
  return LayoutBuilder(
    builder: (ctx, d) {
      // Reserve space for a two-line title and all controls before shrinking the cover below 160.
      final scroll =
          scale > 1.45 ||
          error ||
          d.maxHeight <
              540 + (scale - 1) * 160 + (t.romanizedTitle == null ? 0 : 22);
      Widget cover(double size) => Center(
        child: l.parts.artwork(c, l, t, size.clamp(0, d.maxWidth - 40)),
      );
      final body = Column(
        children: [
          const SizedBox(height: 6),
          Container(
            height: 4,
            width: 32,
            decoration: BoxDecoration(
              color: c.colors.onSurfaceVariant.withValues(alpha: .5),
              borderRadius: BorderRadius.circular(4),
            ),
          ),
          head,
          const SizedBox(height: 12),
          if (scroll)
            cover(200)
          else
            Expanded(
              child: LayoutBuilder(builder: (_, box) => cover(box.maxHeight)),
            ),
          const SizedBox(height: 12),
          meta,
          seek,
          controls,
          const SizedBox(height: 12),
          bottom,
        ],
      );
      if (!scroll) return body;
      return NotificationListener<OverscrollNotification>(
        onNotification: (n) {
          if (n.dragDetails != null && n.overscroll < 0) {
            c.findAncestorStateOfType<_SlidePlayerState>()?.pull(
              -n.overscroll,
              d.maxHeight,
            );
          }
          return false;
        },
        child: NotificationListener<ScrollEndNotification>(
          onNotification: (n) {
            final slide = c.findAncestorStateOfType<_SlidePlayerState>();
            if (slide != null && !slide.closing) {
              if (slide.controller.value > .25 ||
                  (slide.atTop &&
                      (n.dragDetails?.primaryVelocity ?? 0) > 700)) {
                slide.close();
              } else {
                slide.settle(0);
              }
            }
            return false;
          },
          child: SingleChildScrollView(
            primary: true,
            physics: const ClampingScrollPhysics(),
            child: body,
          ),
        ),
      );
    },
  );
}
