part of '../ui.dart';

Widget homePage(BuildContext c, Luma l) => _Home(l);

class _Home extends StatefulWidget {
  const _Home(this.luma);
  final Luma luma;
  @override
  State<_Home> createState() => _HomeState();
}

class _HomeState extends State<_Home> {
  bool pending = false;
  @override
  void initState() {
    super.initState();
    _scheduleLoad();
  }

  @override
  void didUpdateWidget(_Home oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.luma.api != widget.luma.api) _scheduleLoad();
  }

  void _scheduleLoad() {
    pending = true;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      final shell = context.findAncestorStateOfType<_ShellState>();
      if (shell?.homeLoadedFor == widget.luma.api) {
        setState(() => pending = false);
        return;
      }
      shell?.homeLoadedFor = widget.luma.api;
      _load(initial: true);
    });
  }

  Future<void> _load({bool initial = false}) async {
    final l = widget.luma;
    if (!initial && (pending || l.api.home.current.any((s) => s.loading)))
      return;
    setState(() => pending = true);
    try {
      await send(
        context,
        initial
            ? l.cmd.loadHome(commandId: l.id)
            : l.cmd.refreshHome(commandId: l.id),
      );
    } finally {
      if (mounted && widget.luma.api == l.api) setState(() => pending = false);
    }
  }

  @override
  Widget build(BuildContext c) {
    final l = widget.luma;
    final t = c.tokens;
    return watch(l.api.home, (rows) {
      final busy = pending || rows.any((s) => s.loading);
      final empty = rows.every((s) => s.items.isEmpty);
      return RefreshIndicator(
        onRefresh: () => _load(),
        child: ListView(
          physics: const AlwaysScrollableScrollPhysics(),
          padding: EdgeInsets.only(bottom: t.pageInset),
          children: [
            Padding(
              padding: EdgeInsets.symmetric(horizontal: t.pageInset),
              child: top(
                c,
                'Welcome to $appName',
                settings: l,
                trailing: MediaQuery.sizeOf(c).width < t.desktop
                    ? null
                    : action(
                        'Refresh Home',
                        Icons.refresh,
                        busy ? null : () => _load(),
                      ),
              ),
            ),
            _momentControl(c, l, home: true),
            if (busy && empty)
              _homeLoading(c)
            else if (busy)
              const LinearProgressIndicator(semanticsLabel: 'Loading Home'),
            for (final (i, shelf) in rows.indexed)
              if (shelf.items.isNotEmpty)
                _homeShelf(c, l, shelf, first: i == 0)
              else if (shelf.error != null)
                Padding(
                  padding: EdgeInsets.fromLTRB(
                    t.pageInset,
                    t.spaceM,
                    t.pageInset,
                    0,
                  ),
                  child: Text(
                    '${shelf.title} · ${_homeReason(shelf.error!)}',
                    style: c.detail,
                  ),
                ),
            if (empty && !busy)
              Padding(
                padding: EdgeInsets.all(t.pageInset),
                child: const Text('Play something and it will show up here.'),
              ),
          ],
        ),
      );
    });
  }
}

String _homeReason(ErrorCode code) => switch (code) {
  ErrorCode.offline => 'Offline',
  ErrorCode.blocked_by_provider => 'YouTube blocked this network.',
  _ => explain(code),
};

Widget _homeShelf(BuildContext c, Luma l, Shelf shelf, {required bool first}) {
  final t = c.tokens;
  final size = c.large ? t.tile : t.tile * .8;
  final gap = t.spaceS;
  return Column(
    key: ValueKey(shelf.shelfId),
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      Padding(
        padding: EdgeInsets.fromLTRB(
          t.pageInset,
          first ? LumaTokens.headingGap : LumaTokens.sectionGap,
          t.pageInset,
          LumaTokens.headingGap,
        ),
        child: _sectionHeading(c, shelf.title),
      ),
      SizedBox(
        height:
            size +
            gap +
            MediaQuery.textScalerOf(c).scale(
              shelf.items.any((i) => i.romanizedTitle != null)
                  ? LumaTokens.shelfRomanized
                  : LumaTokens.shelfText,
            ),
        child: ListView.separated(
          key: PageStorageKey(shelf.shelfId),
          scrollDirection: Axis.horizontal,
          padding: EdgeInsets.symmetric(horizontal: t.pageInset),
          itemCount: shelf.items.length,
          separatorBuilder: (_, _) => SizedBox(width: t.tileGap),
          itemBuilder: (ctx, i) {
            final item = shelf.items[i];
            final art = item.artwork ?? item.track?.artwork;
            final artist = item.kind == MediaKind.artist;
            final radius = BorderRadius.circular(artist ? size : t.radiusM);
            final song = item.track;
            void menu() => l.parts.songMenu(ctx, l, song!);
            final playlist =
                item.kind == MediaKind.playlist && _playlistActionsEnabled(l);
            final more = song != null || playlist;
            return SizedBox(
              key: ValueKey((item.kind, item.id)),
              width: size,
              child: InkWell(
                onLongPress: song == null ? null : menu,
                onSecondaryTap: song == null ? null : menu,
                onTap: () {
                  if (item.kind != MediaKind.track || item.track == null) {
                    _openResult(ctx, l, item);
                    return;
                  }
                  final start = shelf.items
                      .take(i)
                      .where(
                        (m) => m.kind == MediaKind.track && m.track != null,
                      )
                      .length;
                  send(
                    ctx,
                    l.cmd.playCollection(
                      commandId: l.id,
                      kind: 'homeShelf',
                      id: shelf.shelfId,
                      startIndex: start,
                      shuffle: false,
                    ),
                  );
                },
                borderRadius: BorderRadius.circular(t.radiusM),
                child: Stack(
                  children: [
                    Column(
                      crossAxisAlignment: artist
                          ? CrossAxisAlignment.center
                          : CrossAxisAlignment.start,
                      children: [
                        ClipRRect(
                          borderRadius: radius,
                          child: SizedBox.square(
                            dimension: size,
                            child: art == null
                                ? ColoredBox(
                                    color: c.colors.surfaceContainer,
                                    child: Icon(
                                      artist ? Icons.person : Icons.music_note,
                                      size: t.brandIcon,
                                    ),
                                  )
                                : l.art(art),
                          ),
                        ),
                        SizedBox(height: gap),
                        Padding(
                          padding: EdgeInsets.only(right: more ? 40 : 0),
                          child: Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              if (song?.liked == true) ...[
                                _heart(ctx),
                                const SizedBox(width: 4),
                              ],
                              Flexible(
                                child: Text(
                                  item.title,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: const TextStyle(
                                    fontSize: 14,
                                    height: 1.28,
                                    fontWeight: FontWeight.w800,
                                  ),
                                ),
                              ),
                            ],
                          ),
                        ),
                        if (item.romanizedTitle != null)
                          Text(
                            item.romanizedTitle!,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              color: c.colors.primary,
                              height: 1.28,
                              fontSize: 14,
                            ),
                          ),
                        if (item.subtitle.isNotEmpty)
                          Text(
                            item.subtitle,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: c.detail.copyWith(height: 1.28),
                          ),
                      ],
                    ),
                    if (more)
                      Positioned(
                        right: 0,
                        top: size + gap - 10,
                        child: song != null
                            ? _moreSong(l, song)
                            : _playlistMenu(l, item.id, item.title),
                      ),
                  ],
                ),
              ),
            );
          },
        ),
      ),
    ],
  );
}

Widget _homeLoading(BuildContext c) {
  final t = c.tokens;
  Widget bar(double width, double height) => Container(
    width: width,
    height: height,
    decoration: BoxDecoration(
      color: c.colors.surfaceContainer,
      borderRadius: BorderRadius.circular(t.radiusM),
    ),
  );
  return Semantics(
    label: 'Loading Home',
    liveRegion: true,
    child: Padding(
      padding: EdgeInsets.symmetric(horizontal: t.pageInset),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          for (var row = 0; row < 3; row++) ...[
            const SizedBox(height: LumaTokens.sectionGap),
            bar(t.tile, t.space),
            const SizedBox(height: LumaTokens.headingGap),
            Row(
              spacing: t.tileGap,
              children: [
                for (var i = 0; i < 3; i++)
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        AspectRatio(
                          aspectRatio: 1,
                          child: bar(double.infinity, t.tile),
                        ),
                        SizedBox(height: t.spaceS),
                        bar(t.thumbnail, t.spaceM),
                      ],
                    ),
                  ),
              ],
            ),
          ],
        ],
      ),
    ),
  );
}
