part of '../ui.dart';

class LumaShell extends StatefulWidget {
  const LumaShell(this.luma, {super.key});
  final Luma luma;
  @override
  State<LumaShell> createState() => _ShellState();
}

const destinations = [
  (Slot.search, 'Search', Icons.search),
  (Slot.player, 'Now playing', Icons.graphic_eq),
  (Slot.queue, 'Queue', Icons.queue_music),
  (Slot.library, 'Library', Icons.library_music_outlined),
  (Slot.downloads, 'Downloads', Icons.download_rounded),
];

class _ShellState extends State<LumaShell> {
  Slot page = Slot.search;
  void open(Slot s) => setState(() => page = s);
  @override
  Widget build(BuildContext context) {
    final l = widget.luma;
    return CallbackShortcuts(
      bindings: {
        const SingleActivator(LogicalKeyboardKey.keyK, meta: true): () =>
            open(Slot.search),
        const SingleActivator(LogicalKeyboardKey.keyK, control: true): () =>
            open(Slot.search),
      },
      child: Scaffold(
        body: SafeArea(
          child: LayoutBuilder(
            builder: (c, d) {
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
                        if (s.$1 != Slot.player)
                          action(
                            s.$2,
                            s.$3,
                            () => open(s.$1),
                            color: page == s.$1
                                ? context.colors.primary
                                : context.colors.onSurfaceVariant,
                          ),
                    ],
                  ),
                ],
              );
            },
          ),
        ),
      ),
    );
  }
}
