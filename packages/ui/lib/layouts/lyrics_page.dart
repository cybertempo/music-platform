part of '../ui.dart';

// Only letters determine the paragraph direction. Ignore punctuation, marks,
// symbols and numbers even when they belong to an RTL script block.
final _firstLetter = RegExp(r'\p{L}', unicode: true);
final _rtlLetter = RegExp(
  r'[\u0590-\u08ff\ufb1d-\ufdff\ufe70-\ufefc\u{10800}-\u{10fff}\u{1e800}-\u{1edff}\u{1ee00}-\u{1eeff}]',
  unicode: true,
);

Text _lyricText(BuildContext c, String text, {TextStyle? style}) {
  final first = _firstLetter.firstMatch(text)?.group(0);
  final direction = first == null
      ? Directionality.of(c)
      : _rtlLetter.hasMatch(first)
      ? TextDirection.rtl
      : TextDirection.ltr;
  return Text(
    text,
    style: style,
    textDirection: direction,
    textAlign: TextAlign.start,
  );
}

Widget _withLyrics(Luma l, Widget Function(Feature?) draw) => watch(
  l.api.features,
  (features) => draw(features.where((f) => f.id == 'lyrics').firstOrNull),
);

Widget lyricsPage(BuildContext c, Luma l) => _withLyrics(
  l,
  (feature) =>
      feature?.on == true ? _enabledLyrics(l) : const SizedBox.shrink(),
);

Widget _enabledLyrics(Luma l) => watch(l.api.playback, (p) {
  final t = p.track;
  if (t == null) return const Center(child: Text('Nothing playing'));
  return watch(
    l.api.lyrics(t.trackId),
    (v) => _LyricsPanel(key: ValueKey(t.trackId), l: l, p: p, lyrics: v),
  );
});

class _LyricsPanel extends StatefulWidget {
  const _LyricsPanel({
    super.key,
    required this.l,
    required this.p,
    required this.lyrics,
  });
  final Luma l;
  final Playback p;
  final Lyrics lyrics;
  @override
  State<_LyricsPanel> createState() => _LyricsPanelState();
}

class _LyricsPanelState extends State<_LyricsPanel>
    with SingleTickerProviderStateMixin {
  final currentLine = GlobalKey();
  late final Ticker ticker = createTicker((elapsed) {
    if (elapsed - last < context.tokens.tick) return;
    last = elapsed;
    final next = index();
    if (next != active) {
      setState(() => active = next);
      reveal();
    }
  });
  Duration last = Duration.zero;
  int active = -1;
  int index() {
    final p = widget.p;
    final elapsed = p.status == Status.playing
        ? DateTime.now().millisecondsSinceEpoch - p.sampledAt
        : 0;
    final ms =
        (p.positionMs + elapsed).clamp(0, p.durationMs) -
        widget.lyrics.offsetMs;
    return widget.lyrics.lines.lastIndexWhere((line) => line.startMs <= ms);
  }

  void reveal() {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      final target = currentLine.currentContext;
      if (!mounted || target == null) return;
      Scrollable.of(target).position.ensureVisible(
        target.findRenderObject()!,
        alignment: .42,
        duration: context.motion,
        curve: context.tokens.curve,
      );
    });
  }

  void sync({bool initial = false}) {
    final next = index();
    if (initial || next != active) {
      active = next;
      reveal();
    }
    if (widget.p.status == Status.playing && widget.lyrics.lines.isNotEmpty) {
      if (!ticker.isActive) {
        last = Duration.zero;
        ticker.start();
      }
    } else {
      ticker.stop();
    }
  }

  @override
  void initState() {
    super.initState();
    sync(initial: true);
  }

  @override
  void didUpdateWidget(_LyricsPanel old) {
    super.didUpdateWidget(old);
    sync();
  }

  @override
  void dispose() {
    ticker.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext c) {
    final t = widget.p.track!, v = widget.lyrics, l = widget.l;
    void offset(int delta) => send(
      c,
      l.cmd.setLyricsOffset(
        commandId: l.id,
        trackId: t.trackId,
        ms: v.offsetMs + delta,
      ),
    );
    return Padding(
      padding: EdgeInsets.all(c.tokens.spaceL),
      child: Column(
        children: [
          if (v.lines.isNotEmpty && l.supports(UiCapability.lyricsOffset))
            Wrap(
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                action(
                  'Lyrics earlier by 100 milliseconds',
                  Icons.remove,
                  () => offset(-100),
                ),
                Text('${v.offsetMs} ms', style: c.detail),
                action(
                  'Lyrics later by 100 milliseconds',
                  Icons.add,
                  () => offset(100),
                ),
              ],
            ),
          Expanded(
            child: SingleChildScrollView(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  top(c, 'Lyrics'),
                  c.gap,
                  _lyricText(c, t.title, style: c.headline),
                  if (t.romanizedTitle != null)
                    _lyricText(c, t.romanizedTitle!, style: c.detail),
                  c.gap,
                  if (v.lines.isEmpty)
                    for (final line
                        in (v.plain ?? 'Lyrics unavailable for this recording.')
                            .split(RegExp(r'\r\n?|\n')))
                      _lyricText(c, line),
                  for (final (i, line) in v.lines.indexed)
                    Semantics(
                      key: i == active ? currentLine : null,
                      container: true,
                      liveRegion: i == active,
                      selected: i == active,
                      label: i == active ? 'Current line' : null,
                      child: ListTile(
                        selected: i == active,
                        selectedTileColor: c.colors.surfaceContainer,
                        title: _lyricText(
                          c,
                          line.text,
                          style: TextStyle(
                            color: i == active
                                ? c.colors.primary
                                : c.colors.onSurfaceVariant,
                            fontWeight: i == active
                                ? FontWeight.bold
                                : FontWeight.normal,
                          ),
                        ),
                        onTap: () => send(
                          c,
                          l.cmd.seek(
                            commandId: l.id,
                            ms: (line.startMs + v.offsetMs).clamp(
                              0,
                              widget.p.durationMs,
                            ),
                          ),
                        ),
                      ),
                    ),
                  Text(v.sourceLabel, style: c.detail),
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }
}

Widget _phoneLyrics(Luma l) => Builder(
  builder: (c) => _withLyrics(l, (feature) {
    if (feature?.on != true) {
      final route = ModalRoute.of(c);
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (c.mounted && route?.isCurrent == true) Navigator.pop(c);
      });
      return const SizedBox.shrink();
    }
    return Column(
      children: [
        Padding(
          padding: EdgeInsets.symmetric(horizontal: c.tokens.spaceL),
          child: top(c, 'Lyrics', trailing: const CloseButton()),
        ),
        Expanded(child: l.block(Slot.lyrics)),
      ],
    );
  }),
);
