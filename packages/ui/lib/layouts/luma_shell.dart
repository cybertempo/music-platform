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
  Slot page = Slot.home;
  AppApi? homeLoadedFor;
  void open(Slot s) {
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
    setState(() => page = s);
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
          tokens: context.tokens,
        ),
        child: Builder(builder: _layout),
      );
    });
  }

  Widget _layout(BuildContext context) {
    final l = widget.luma;
    return Focus(
      autofocus: true,
      onKeyEvent: (node, event) {
        if (event is! KeyDownEvent ||
            MediaQuery.sizeOf(context).width < context.tokens.desktop)
          return KeyEventResult.ignored;
        final target = FocusManager.instance.primaryFocus?.context;
        if (target?.findAncestorWidgetOfExactType<EditableText>() != null ||
            target?.findAncestorWidgetOfExactType<Slider>() != null)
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
              volume: (p.volume + (key == LogicalKeyboardKey.arrowUp ? 5 : -5))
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
                  return Column(
                    children: [
                      Expanded(
                        child: AnimatedSwitcher(
                          duration: c.motion,
                          switchInCurve: c.tokens.curve,
                          child: KeyedSubtree(
                            key: ValueKey(page),
                            child: l.block(page),
                          ),
                        ),
                      ),
                      if (page != Slot.player)
                        Padding(
                          padding: EdgeInsets.symmetric(
                            horizontal: c.tokens.spaceM,
                          ),
                          child: l.block(Slot.mini),
                        ),
                      Row(
                        mainAxisAlignment: MainAxisAlignment.spaceEvenly,
                        children: [
                          for (final s in destinations)
                            if (s.$1 != Slot.player && s.$1 != Slot.sources)
                              IconButton(
                                tooltip: s.$2,
                                onPressed: () => open(s.$1),
                                icon: s.$1 == Slot.settings
                                    ? _settingsIcon(c, l, s.$3)
                                    : Icon(s.$3),
                                color:
                                    (page == Slot.appearance
                                            ? Slot.settings
                                            : page) ==
                                        s.$1
                                    ? c.colors.primary
                                    : c.colors.onSurfaceVariant,
                              ),
                        ],
                      ),
                    ],
                  );
                },
              ),
            ),
          ),
        ),
      ),
    );
  }
}
