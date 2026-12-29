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
          padding: EdgeInsets.symmetric(vertical: t.spaceL),
          children: [
            Padding(
              padding: EdgeInsets.symmetric(horizontal: t.spaceL),
              child: top(
                c,
                'Welcome to $appName',
                action(
                  'Refresh Home',
                  Icons.refresh,
                  busy ? null : () => _load(),
                ),
              ),
            ),
            if (busy)
              const LinearProgressIndicator(semanticsLabel: 'Loading Home'),
            for (final shelf in rows)
              if (shelf.items.isNotEmpty)
                _homeShelf(c, l, shelf)
              else if (shelf.error != null)
                Padding(
                  padding: EdgeInsets.fromLTRB(t.spaceL, t.spaceM, t.spaceL, 0),
                  child: Text(
                    '${shelf.title} · ${_homeReason(shelf.error!)}',
                    style: c.detail,
                  ),
                ),
            if (empty && !busy)
              Padding(
                padding: EdgeInsets.all(t.spaceL),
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

Widget _homeShelf(BuildContext c, Luma l, Shelf shelf) {
  final t = c.tokens;
  final size = c.large ? t.tile : t.tile * .8;
  final gap = t.spaceS;
  return Column(
    key: ValueKey(shelf.shelfId),
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      Padding(
        padding: EdgeInsets.fromLTRB(t.spaceL, t.spaceL, t.spaceL, t.spaceM),
        child: Semantics(
          header: true,
          child: Text(
            shelf.title,
            style: Theme.of(c).textTheme.titleLarge
                ?.copyWith(fontWeight: FontWeight.w800),
          ),
        ),
      ),
      SizedBox(
        height: size + gap + MediaQuery.textScalerOf(c).scale(72),
        child: ListView.separated(
          key: PageStorageKey(shelf.shelfId),
          scrollDirection: Axis.horizontal,
          padding: EdgeInsets.symmetric(horizontal: t.spaceL),
          itemCount: shelf.items.length,
          separatorBuilder: (_, _) => SizedBox(width: t.tileGap),
          itemBuilder: (ctx, i) {
            final item = shelf.items[i];
            final art = item.artwork ?? item.track?.artwork;
            final artist = item.kind == MediaKind.artist;
            final radius = BorderRadius.circular(artist ? size : t.radiusM);
            return SizedBox(
              key: ValueKey((item.kind, item.id)),
              width: size,
              child: InkWell(
                onTap: () => _openResult(ctx, l, item),
                borderRadius: BorderRadius.circular(t.radiusM),
                child: Column(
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
                    Text(
                      item.title,
                      maxLines: item.romanizedTitle == null ? 2 : 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(fontWeight: FontWeight.w800),
                    ),
                    if (item.romanizedTitle != null)
                      Text(
                        item.romanizedTitle!,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(color: c.colors.primary),
                      ),
                    if (item.subtitle.isNotEmpty)
                      Text(
                        item.subtitle,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: c.detail,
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
