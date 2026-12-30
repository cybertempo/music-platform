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

const _phoneTabs = [
  (Slot.home, 'Home', Icons.home_outlined),
  (Slot.search, 'Search', Icons.search),
  (Slot.queue, 'Queue', Icons.queue_music),
  (Slot.library, 'Library', Icons.library_music_outlined),
  (Slot.downloads, 'Downloads', Icons.download_rounded),
];

class _ShellState extends State<LumaShell> {
  final history = [Slot.home];
  VoidCallback? _cancelLaunch;
  @override
  void initState() {
    super.initState();
    _checkLaunch();
  }

  @override
  void didUpdateWidget(LumaShell old) {
    super.didUpdateWidget(old);
    if (old.luma.api != widget.luma.api) _checkLaunch();
  }

  void _checkLaunch() {
    _cancelLaunch?.call();
    final taste = widget.luma.api.taste;
    if (taste.current.status == TasteStatus.needed) {
      history
        ..clear()
        ..add(Slot.tasteSetup);
    } else if (taste.current.status == TasteStatus.unavailable) {
      // The adapter may still be starting. Only the first available snapshot
      // decides whether to present setup. Done can publish before Home is ready.
      _cancelLaunch = taste.changes
          .where((v) => v.status != TasteStatus.unavailable)
          .take(1)
          .listen((v) {
            if (mounted && v.status == TasteStatus.needed)
              setState(() {
                history
                  ..clear()
                  ..add(Slot.tasteSetup);
              });
          })
          .cancel;
    }
  }

  @override
  void dispose() {
    _cancelLaunch?.call();
    super.dispose();
  }

  void leaveSetup({required bool finished}) {
    if (page != Slot.tasteSetup) return;
    if (!finished && history.length > 1) {
      popPage();
      return;
    }
    if (finished) homeLoadedFor = widget.luma.api;
    setState(() {
      tab = Slot.home;
      history
        ..clear()
        ..add(Slot.home);
    });
  }

  void setupStep(bool Function()? backStep) {
    setState(() {
      if (backStep == null) {
        steps.remove(Slot.tasteSetup);
      } else {
        steps[Slot.tasteSetup] = [backStep];
      }
    });
  }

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
    final setup = page == Slot.tasteSetup;
    // Scaffold consumes the keyboard inset before building its body.
    final keyboardOpen = setup && MediaQuery.viewInsetsOf(context).bottom > 0;
    final inner = setup && (steps[page]?.isNotEmpty ?? false);
    return PopScope<Object?>(
      canPop: history.length == 1 && !inner,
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
              (history.length > 1 || inner) &&
              ModalRoute.isCurrentOf(context) == true) {
            back();
            return KeyEventResult.handled;
          }
          if (setup) return KeyEventResult.ignored;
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
          bindings: setup
              ? const {}
              : {
                  const SingleActivator(
                    LogicalKeyboardKey.keyK,
                    meta: true,
                  ): () =>
                      open(Slot.search),
                  const SingleActivator(
                    LogicalKeyboardKey.keyK,
                    control: true,
                  ): () =>
                      open(Slot.search),
                },
          child: watch(
            l.api.notices,
            (items) => Scaffold(
              bottomNavigationBar: items.isEmpty ? null : _notices(l, items),
              body: SafeArea(
                child: _withWarning(
                  l,
                  LayoutBuilder(
                    builder: (c, d) {
                      if (setup)
                        return _SetupKeyboard(
                          open: keyboardOpen,
                          child: content(page),
                        );
                      if (d.maxWidth >= c.tokens.desktop)
                        return _desktop(c, l, page, open);
                      final playing = page == Slot.player;
                      final under = playing
                          ? history[history.length - 2]
                          : page;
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
                                        horizontal: c.tokens.pageInset,
                                      ),
                                      child: GestureDetector(
                                        onVerticalDragEnd: (d) {
                                          if (l.api.playback.current.track !=
                                                  null &&
                                              ((d.primaryVelocity ?? 0) <
                                                      -200 ||
                                                  miniDrag < -24))
                                            open(Slot.player);
                                        },
                                        onVerticalDragStart: (_) =>
                                            miniDrag = 0,
                                        onVerticalDragUpdate: (d) =>
                                            miniDrag += d.delta.dy,
                                        child: l.block(Slot.mini),
                                      ),
                                    ),
                                    _phoneNavigation(c),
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
      ),
    );
  }

  Widget _phoneNavigation(BuildContext c) {
    final scaler = MediaQuery.textScalerOf(c)
        .clamp(maxScaleFactor: LumaTokens.phoneTabMaxScale);
    return SizedBox(
      height: LumaTokens.phoneBarHeight,
      child: Row(
        children: [
          for (final (slot, name, icon) in _phoneTabs)
            Expanded(
              child: Semantics(
                button: true,
                selected: tab == slot,
                child: Tooltip(
                  message: name,
                  child: InkWell(
                    onTap: () => select(slot),
                    child: IconTheme.merge(
                      data: IconThemeData(
                        color: tab == slot
                            ? c.colors.primary
                            : c.colors.onSurfaceVariant,
                      ),
                      child: Column(
                        mainAxisAlignment: MainAxisAlignment.center,
                        children: [
                          Icon(icon, size: LumaTokens.phoneTabIconSize),
                          const SizedBox(height: 4),
                          Flexible(
                            child: Padding(
                              padding: EdgeInsets.symmetric(
                                horizontal: c.tokens.spaceXs,
                              ),
                              child: FittedBox(
                                fit: BoxFit.scaleDown,
                                child: Text(
                                  name,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  textScaler: scaler,
                                  style: TextStyle(
                                    fontSize: LumaTokens.phoneTabTextSize,
                                    color: tab == slot
                                        ? c.colors.primary
                                        : c.colors.onSurfaceVariant,
                                  ),
                                ),
                              ),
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
      ),
    );
  }

  double miniDrag = 0;
}
