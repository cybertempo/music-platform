part of '../ui.dart';

void _open(BuildContext c, Slot s) =>
    c.findAncestorStateOfType<_ShellState>()?.open(s);

class LumaShell extends StatefulWidget {
  const LumaShell(this.luma, {super.key});
  final Luma luma;
  @override
  State<LumaShell> createState() => _ShellState();
}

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
          child: Column(
            children: [
              Expanded(child: l.block(page)),
              if (page != Slot.player)
                Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 10),
                  child: l.block(Slot.mini),
                ),
              SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                child: Row(
                  children: [
                    for (final s in [Slot.search, Slot.player, Slot.queue])
                      TextButton(
                        onPressed: () => open(s),
                        child: Text(
                          s == Slot.player
                              ? 'Now playing'
                              : s == Slot.queue
                              ? 'Queue'
                              : 'Search',
                          style: TextStyle(
                            color: page == s
                                ? context.colors.primary
                                : context.colors.onSurfaceVariant,
                          ),
                        ),
                      ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
