part of '../ui.dart';

// These small bundled subsets are only for native language labels.
const _labelFonts = <String, String>{
  'ko': 'packages/ui/NotoSansKRLabel',
  'ar': 'packages/ui/NotoSansArabicLabel',
  'ur': 'packages/ui/NotoSansArabicLabel',
  'ja': 'packages/ui/NotoSansJPLabel',
  'zh': 'packages/ui/NotoSansJPLabel',
  'te': 'packages/ui/NotoSansTeluguLabel',
  'kn': 'packages/ui/NotoSansKannadaLabel',
  'pa': 'packages/ui/NotoSansGurmukhiLabel',
  'bn': 'packages/ui/NotoSansBengaliLabel',
  'gu': 'packages/ui/NotoSansGujaratiLabel',
};
Widget tasteSetup(BuildContext c, Luma l) =>
    _TasteSetup(l, key: ObjectKey(l.api));

class _SetupKeyboard extends InheritedWidget {
  const _SetupKeyboard({required this.open, required super.child});
  final bool open;
  @override
  bool updateShouldNotify(_SetupKeyboard oldWidget) => oldWidget.open != open;
}

class _TasteSetup extends StatefulWidget {
  const _TasteSetup(this.l, {super.key});
  final Luma l;
  @override
  State<_TasteSetup> createState() => _TasteSetupState();
}

class _TasteSetupState extends State<_TasteSetup> {
  Luma get l => widget.l;
  _ShellState? get shell => context.findAncestorStateOfType<_ShellState>();
  late final first = l.api.taste.current.status == TasteStatus.needed;
  final query = TextEditingController();
  final scroll = ScrollController();
  // Only the order is local. The read supplies the selected set.
  final order = <String>[];
  bool artists = false, finishing = false, canContinue = false, closing = false;
  VoidCallback? cancelDelay;
  int lookup = 0;
  ErrorCode? failure;

  @override
  void dispose() {
    cancelDelay?.call();
    query.dispose();
    scroll.dispose();
    super.dispose();
  }

  void selectLanguage(String code) {
    final selected = l.api.taste.current.languages
        .where((v) => v.picked)
        .map((v) => v.code)
        .toSet();
    order.removeWhere((id) => !selected.contains(id));
    order.addAll(selected.where((id) => !order.contains(id)));
    if (!order.remove(code)) order.add(code);
    send(
      context,
      l.cmd.setTasteLanguages(commandId: l.id, codes: List.unmodifiable(order)),
    );
  }

  bool back() {
    if (finishing || closing) return true;
    if (!artists) return false;
    FocusScope.of(context).unfocus();
    lookup++;
    query.clear();
    shell?.setupStep(null);
    setState(() {
      artists = false;
      failure = null;
    });
    return true;
  }

  void next() {
    setState(() => artists = true);
    shell?.setupStep(back);
    load();
  }

  Future<void> load({bool search = false}) async {
    final seq = ++lookup;
    if (scroll.hasClients) scroll.jumpTo(0);
    setState(() => failure = null);
    final reply = await (search
        ? l.cmd.searchTasteArtists(commandId: l.id, query: query.text)
        : l.cmd.loadTasteArtists(commandId: l.id));
    if (mounted &&
        seq == lookup &&
        reply is Rejected &&
        reply.reason != ErrorCode.cancelled) {
      setState(() => failure = reply.reason);
    }
  }

  void leave(bool done) {
    cancelDelay?.call();
    final host = shell;
    host?.setupStep(null);
    host?.leaveSetup(finished: done);
  }

  Future<void> skip() async {
    if (closing || finishing) return;
    setState(() => closing = true);
    final ok = await send(context, l.cmd.skipTasteSetup(commandId: l.id));
    if (!mounted) return;
    if (ok) {
      leave(false);
    } else {
      setState(() => closing = false);
    }
  }

  Future<void> finish() async {
    if (finishing || closing) return;
    FocusScope.of(context).unfocus();
    setState(() => finishing = true);
    cancelDelay =
        Stream<int>.periodic(
          const Duration(seconds: 5),
          (tick) => tick,
        ).take(1).listen((_) {
          if (mounted) setState(() => canContinue = true);
        }).cancel;
    final ok = await send(context, l.cmd.finishTasteSetup(commandId: l.id));
    if (!mounted) return;
    cancelDelay?.call();
    if (ok) {
      leave(true);
    } else {
      setState(() {
        finishing = false;
        canContinue = false;
      });
    }
  }

  @override
  Widget build(BuildContext c) => watch(l.api.taste, (t) {
    final compact =
        artists &&
        (c.dependOnInheritedWidgetOfExactType<_SetupKeyboard>()?.open ??
            (MediaQuery.viewInsetsOf(c).bottom > 0));
    if (t.status == TasteStatus.unavailable) return const SizedBox.shrink();
    if (finishing)
      return Center(
        child: SingleChildScrollView(
          padding: _pagePadding(c),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            spacing: LumaTokens.sectionGap,
            children: [
              const CircularProgressIndicator(),
              Semantics(
                liveRegion: true,
                child: _sectionHeading(c, 'Getting your music ready'),
              ),
              if (canContinue)
                FilledButton(
                  onPressed: () => leave(true),
                  child: const Text('Continue'),
                ),
            ],
          ),
        ),
      );
    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 760),
        child: Padding(
          padding: _pagePadding(c),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              top(
                c,
                'Your music taste',
                back: artists || !first,
                singleLine: compact,
                trailing: TextButton(
                  onPressed: closing ? null : skip,
                  child: Text(first ? 'Skip' : 'Close'),
                ),
              ),
              Row(
                spacing: c.tokens.spaceS,
                children: [
                  for (int i = 0; i < 2; i++)
                    Expanded(
                      child: AnimatedContainer(
                        duration: c.motion,
                        height: 4,
                        decoration: BoxDecoration(
                          borderRadius: BorderRadius.circular(c.tokens.radiusS),
                          color: i == 0 || artists
                              ? c.colors.primary
                              : c.colors.surfaceContainerHighest,
                        ),
                      ),
                    ),
                ],
              ),
              Expanded(
                child: artists ? artistPage(c, t, compact) : languages(c, t),
              ),
              if (!compact) ...[
                const SizedBox(height: LumaTokens.headingGap),
                SizedBox(
                  height: LumaTokens.singleRowHeight,
                  child: FilledButton(
                    onPressed: closing
                        ? null
                        : artists
                        ? finish
                        : next,
                    child: Text(artists ? 'Done' : 'Next'),
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  });

  Widget languages(BuildContext c, Taste t) => ListView(
    padding: const EdgeInsets.only(top: LumaTokens.sectionGap),
    children: [
      _sectionHeading(c, 'What languages do you listen to?'),
      const SizedBox(height: LumaTokens.headingGap),
      Text('Choose as many as you like.', style: c.detail),
      const SizedBox(height: LumaTokens.sectionGap),
      LayoutBuilder(
        builder: (c, box) {
          final gap = c.tokens.spaceM;
          final n = (box.maxWidth / (c.large ? 240 : 150)).floor().clamp(1, 4);
          return Wrap(
            spacing: gap,
            runSpacing: gap,
            children: [
              for (final lang in t.languages)
                SizedBox(
                  key: ValueKey(lang.code),
                  width: (box.maxWidth - (n - 1) * gap) / n,
                  child: Semantics(
                    button: true,
                    selected: lang.picked,
                    child: Material(
                      color: lang.picked
                          ? c.colors.primaryContainer
                          : c.colors.surfaceContainer,
                      shape: RoundedRectangleBorder(
                        borderRadius: BorderRadius.circular(c.tokens.radiusM),
                        side: lang.picked
                            ? BorderSide(color: c.colors.primary)
                            : BorderSide.none,
                      ),
                      clipBehavior: Clip.antiAlias,
                      child: InkWell(
                        onTap: () => selectLanguage(lang.code),
                        child: Padding(
                          padding: EdgeInsets.all(c.tokens.spaceL),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Row(
                                children: [
                                  Expanded(
                                    child: Text(
                                      lang.nativeName,
                                      textAlign: TextAlign.left,
                                      textDirection:
                                          lang.code == 'ar' || lang.code == 'ur'
                                          ? TextDirection.rtl
                                          : null,
                                      style: TextStyle(
                                        fontFamily: _labelFonts[lang.code],
                                        fontSize: LumaTokens.sectionTitleSize,
                                        fontWeight: FontWeight.w800,
                                        color: lang.picked
                                            ? c.colors.onPrimaryContainer
                                            : c.colors.onSurface,
                                      ),
                                    ),
                                  ),
                                  if (lang.picked)
                                    Icon(
                                      Icons.check,
                                      size: 18,
                                      color: c.colors.onPrimaryContainer,
                                    ),
                                ],
                              ),
                              SizedBox(height: c.tokens.spaceXs),
                              Text(
                                lang.name,
                                style: c.detail.copyWith(
                                  color: lang.picked
                                      ? c.colors.onPrimaryContainer
                                      : null,
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
            ],
          );
        },
      ),
    ],
  );

  Widget artistPage(BuildContext c, Taste t, bool compact) {
    final error = t.error ?? failure;
    final indices = {for (final (i, a) in t.artists.indexed) a.artistId: i};
    return CustomScrollView(
      controller: scroll,
      keyboardDismissBehavior: ScrollViewKeyboardDismissBehavior.onDrag,
      slivers: [
        if (!compact)
          SliverToBoxAdapter(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const SizedBox(height: LumaTokens.sectionGap),
                _sectionHeading(c, 'Which artists do you like?'),
                SizedBox(height: c.tokens.spaceS),
                Text('Pick 3 or more for better picks', style: c.detail),
                const SizedBox(height: LumaTokens.headingGap),
              ],
            ),
          ),
        PinnedHeaderSliver(
          child: ColoredBox(
            color: c.colors.surface,
            child: Padding(
              padding: EdgeInsets.symmetric(vertical: c.tokens.spaceS),
              child: TextField(
                controller: query,
                onChanged: (_) => load(search: true),
                textInputAction: TextInputAction.search,
                decoration: InputDecoration(
                  hintText: 'Search artists',
                  prefixIcon: const Icon(Icons.search),
                  border: OutlineInputBorder(
                    borderRadius: BorderRadius.circular(c.tokens.searchRadius),
                  ),
                  suffixIcon: query.text.isEmpty
                      ? null
                      : action('Clear search', Icons.close, () {
                          query.clear();
                          load(search: true);
                        }),
                ),
              ),
            ),
          ),
        ),
        const SliverToBoxAdapter(
          child: SizedBox(height: LumaTokens.headingGap),
        ),
        if (!t.loading && error != null)
          SliverToBoxAdapter(
            child: Column(
              children: [
                Text(_homeReason(error)),
                TextButton(
                  onPressed: () => load(search: query.text.isNotEmpty),
                  child: const Text('Retry'),
                ),
              ],
            ),
          )
        else if (!t.loading && t.artists.isEmpty)
          SliverToBoxAdapter(
            child: Text(
              query.text.isEmpty
                  ? 'Search for an artist or finish now.'
                  : 'No artists found. Try another name.',
            ),
          )
        else
          SliverLayoutBuilder(
            builder: (c, constraints) {
              final width = constraints.crossAxisExtent;
              final gap = c.tokens.spaceM;
              final n = (width / (c.large ? 144 : 100)).floor().clamp(1, 5);
              final size = (width - gap * (n - 1)) / n;
              return SliverGrid.builder(
                gridDelegate: SliverGridDelegateWithFixedCrossAxisCount(
                  crossAxisCount: n,
                  crossAxisSpacing: gap,
                  mainAxisSpacing: c.tokens.spaceL,
                  mainAxisExtent:
                      size +
                      c.tokens.spaceS +
                      MediaQuery.textScalerOf(c).scale(40),
                ),
                findChildIndexCallback: (key) =>
                    key is ValueKey<String> ? indices[key.value] : null,
                itemCount: t.loading ? n * 3 : t.artists.length,
                itemBuilder: (c, i) {
                  if (t.loading)
                    return Semantics(
                      label: i == 0 ? 'Loading artists' : null,
                      child: Column(
                        children: [
                          Container(
                            width: size,
                            height: size,
                            decoration: BoxDecoration(
                              shape: BoxShape.circle,
                              color: c.colors.surfaceContainer,
                            ),
                          ),
                          SizedBox(height: c.tokens.spaceS),
                          Container(
                            width: size * .7,
                            height: c.tokens.spaceM,
                            color: c.colors.surfaceContainer,
                          ),
                        ],
                      ),
                    );
                  final a = t.artists[i];
                  return Semantics(
                    key: ValueKey(a.artistId),
                    selected: a.picked,
                    button: true,
                    child: InkWell(
                      borderRadius: BorderRadius.circular(c.tokens.radiusM),
                      onTap: () => send(
                        c,
                        l.cmd.setTasteArtist(
                          commandId: l.id,
                          artistId: a.artistId,
                          on: !a.picked,
                        ),
                      ),
                      child: Column(
                        children: [
                          SizedBox.square(
                            dimension: size,
                            child: Stack(
                              fit: StackFit.expand,
                              children: [
                                ClipOval(
                                  child: a.artwork == null
                                      ? ColoredBox(
                                          color: c.colors.surfaceContainer,
                                          child: const Icon(Icons.person),
                                        )
                                      : l.art(a.artwork!),
                                ),
                                if (a.picked) ...[
                                  DecoratedBox(
                                    decoration: BoxDecoration(
                                      shape: BoxShape.circle,
                                      border: Border.all(
                                        width: 3,
                                        color: c.colors.primary,
                                      ),
                                    ),
                                  ),
                                  Positioned(
                                    right: 4,
                                    bottom: 4,
                                    child: CircleAvatar(
                                      radius: 14,
                                      backgroundColor: c.colors.primary,
                                      child: Icon(
                                        Icons.check,
                                        size: 18,
                                        color: c.colors.onPrimary,
                                      ),
                                    ),
                                  ),
                                ],
                              ],
                            ),
                          ),
                          SizedBox(height: c.tokens.spaceS),
                          Text(
                            a.name,
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                            textAlign: TextAlign.center,
                            style: const TextStyle(
                              fontWeight: FontWeight.w800,
                              fontSize: 14,
                              height: 1.3,
                            ),
                          ),
                        ],
                      ),
                    ),
                  );
                },
              );
            },
          ),
      ],
    );
  }
}
