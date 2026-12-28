part of '../ui.dart';

class LumaShell extends StatefulWidget {
  const LumaShell(this.luma, {super.key});
  final Luma luma;
  @override
  State<LumaShell> createState() => _ShellState();
}

const destinations = [
  (Slot.home, 'Home', Icons.home_outlined),
  (Slot.search, 'Search', Icons.search),
  (Slot.player, 'Now playing', Icons.graphic_eq),
  (Slot.queue, 'Queue', Icons.queue_music),
  (Slot.library, 'Library', Icons.library_music_outlined),
  (Slot.downloads, 'Downloads', Icons.download_rounded),
  (Slot.sources, 'Sources', Icons.cloud_outlined),
  (Slot.settings, 'Settings', Icons.settings_outlined),
];

class _ShellState extends State<LumaShell> {
  final history = [Slot.home];
  Slot get page => history.last;
  Slot tab = Slot.home;
  final steps = <Slot, List<bool Function()>>{};
  final slide = GlobalKey<_SlidePlayerState>();
  void back() {
    if (steps[page]?.reversed.any((step) => step()) == true) return;
    if (page == Slot.player && slide.currentState != null) {
      slide.currentState!.close();
      return;
    }
    popPage();
  }

  void popPage() {
    if (mounted && history.length > 1)
      setState(() {
        history.removeLast();
        if (history.length == 1) tab = Slot.home;
      });
  }

  void select(Slot s) => open(s, tabTap: true);
  Widget content(Slot s) =>
      KeyedSubtree(key: PageStorageKey(s), child: widget.luma.block(s));
  AppApi? homeLoadedFor;
  void open(Slot s, {bool tabTap = false}) {
    if (s == Slot.settings) {
      final l = widget.luma;
      final version = _unseenVersion(l);
      if (version != null)
        send(
          context,
          l.cmd.setUiPref(
            commandId: l.id,
            key: _dismissedUpdate(version),
            value: version,
          ),
        );
    }
    setState(() {
      if (tabTap) {
        history.length = 1;
        tab = s;
      }
      final index = history.indexOf(s);
      if (index < 0) {
        history.add(s);
      } else {
        history.length = index + 1;
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final l = widget.luma;
    final host = Theme.of(context);
    return watch(l.api.uiPrefs, (prefs) {
      final profile = ColourProfile.fromPrefs(prefs);
      return Theme(
        data: skin(
          host.brightness,
          oled: host.colorScheme.surface == const Color(0xff000000),
          profile: profile,
          accent: customAccent(prefs),
          tokens: context.tokens,
        ),
        child: Builder(builder: _layout),
      );
    });
  }

  Widget _layout(BuildContext context) {
    final l = widget.luma;
    return PopScope<Object?>(
      canPop: history.length == 1,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop) back();
      },
      child: Focus(
        autofocus: true,
        onKeyEvent: (node, event) {
          if (event is! KeyDownEvent ||
              MediaQuery.sizeOf(context).width < context.tokens.desktop)
            return KeyEventResult.ignored;
          final target = FocusManager.instance.primaryFocus?.context;
          if (target?.findAncestorWidgetOfExactType<EditableText>() != null)
            return KeyEventResult.ignored;
          if (event.logicalKey == LogicalKeyboardKey.escape &&
              history.length > 1 &&
              ModalRoute.isCurrentOf(context) == true) {
            back();
            return KeyEventResult.handled;
          }
          if (target?.findAncestorWidgetOfExactType<Slider>() != null)
            return KeyEventResult.ignored;
          final p = l.api.playback.current;
          final key = event.logicalKey;
          if (key == LogicalKeyboardKey.space) {
            send(
              context,
              p.status == Status.playing
                  ? l.cmd.pause(commandId: l.id)
                  : l.cmd.resume(commandId: l.id),
            );
          } else if (key == LogicalKeyboardKey.arrowLeft ||
              key == LogicalKeyboardKey.arrowRight) {
            send(
              context,
              l.cmd.seekBy(
                commandId: l.id,
                ms: key == LogicalKeyboardKey.arrowLeft ? -10000 : 10000,
              ),
            );
          } else if (key == LogicalKeyboardKey.arrowDown ||
              key == LogicalKeyboardKey.arrowUp) {
            send(
              context,
              l.cmd.setVolume(
                commandId: l.id,
                volume:
                    (p.volume + (key == LogicalKeyboardKey.arrowUp ? 5 : -5))
                        .clamp(0, 100),
              ),
            );
          } else {
            return KeyEventResult.ignored;
          }
          return KeyEventResult.handled;
        },
        child: CallbackShortcuts(
          bindings: {
            const SingleActivator(LogicalKeyboardKey.keyK, meta: true): () =>
                open(Slot.search),
            const SingleActivator(LogicalKeyboardKey.keyK, control: true): () =>
                open(Slot.search),
          },
          child: Scaffold(
            body: SafeArea(
              child: _withWarning(
                l,
                LayoutBuilder(
                  builder: (c, d) {
                    if (d.maxWidth >= c.tokens.desktop)
                      return _desktop(c, l, page, open);
                    final playing = page == Slot.player;
                    final under = playing ? history[history.length - 2] : page;
                    return Stack(
                      fit: StackFit.expand,
                      children: [
                        ExcludeFocus(
                          excluding: playing,
                          child: ExcludeSemantics(
                            excluding: playing,
                            child: IgnorePointer(
                              ignoring: playing,
                              child: Column(
                                children: [
                                  Expanded(child: content(under)),
                                  Padding(
                                    padding: EdgeInsets.symmetric(
                                      horizontal: c.tokens.spaceM,
                                    ),
                                    child: GestureDetector(
                                      onVerticalDragEnd: (d) {
                                        if (l.api.playback.current.track !=
                                                null &&
                                            ((d.primaryVelocity ?? 0) < -200 ||
                                                miniDrag < -24))
                                          open(Slot.player);
                                      },
                                      onVerticalDragStart: (_) => miniDrag = 0,
                                      onVerticalDragUpdate: (d) =>
                                          miniDrag += d.delta.dy,
                                      child: l.block(Slot.mini),
                                    ),
                                  ),
                                  Row(
                                    mainAxisAlignment:
                                        MainAxisAlignment.spaceEvenly,
                                    children: [
                                      for (final s in destinations)
                                        if (s.$1 != Slot.player &&
                                            s.$1 != Slot.sources)
                                          IconButton(
                                            tooltip: s.$2,
                                            onPressed: () => select(s.$1),
                                            icon: s.$1 == Slot.settings
                                                ? _settingsIcon(c, l, s.$3)
                                                : Icon(s.$3),
                                            color: tab == s.$1
                                                ? c.colors.primary
                                                : c.colors.onSurfaceVariant,
                                          ),
                                    ],
                                  ),
                                ],
                              ),
                            ),
                          ),
                        ),
                        if (playing)
                          _SlidePlayer(
                            key: slide,
                            onClosed: () {
                              if (page == Slot.player) popPage();
                            },
                            child: content(page),
                          ),
                      ],
                    );
                  },
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  double miniDrag = 0;
}
