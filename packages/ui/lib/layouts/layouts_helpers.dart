part of '../ui.dart';

void _open(BuildContext c, Slot s) =>
    c.findAncestorStateOfType<_ShellState>()?.open(s);

void _back(BuildContext c) => c.findAncestorStateOfType<_ShellState>()?.back();

class _SlidePlayer extends StatefulWidget {
  const _SlidePlayer({super.key, required this.onClosed, required this.child});
  final VoidCallback onClosed;
  final Widget child;
  @override
  State<_SlidePlayer> createState() => _SlidePlayerState();
}

class _SlidePlayerState extends State<_SlidePlayer>
    with SingleTickerProviderStateMixin {
  late final controller = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 260),
    value: 1,
  );
  bool started = false, closing = false;
  final scroll = ScrollController();
  void pull(double dy, double height) {
    if (!closing) controller.value += dy / height;
  }

  bool get atTop =>
      !scroll.hasClients || scroll.positions.every((p) => p.pixels <= 0);
  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (!started) {
      started = true;
      if (context.motion == Duration.zero) {
        controller.value = 0;
      } else {
        settle(0);
      }
    }
  }

  void settle(double end) {
    if (context.motion == Duration.zero) {
      controller.value = end;
      if (end == 1) widget.onClosed();
      return;
    }
    controller
        .animateTo(
          end,
          curve: end == 0 ? Curves.easeOutBack : Curves.easeOutCubic,
        )
        .then((_) {
          if (mounted && end == 1) widget.onClosed();
        });
  }

  void close() {
    if (!closing) {
      closing = true;
      settle(1);
    }
  }

  @override
  void dispose() {
    controller.dispose();
    scroll.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext c) => LayoutBuilder(
    builder: (c, d) => AnimatedBuilder(
      animation: controller,
      builder: (c, child) => Transform.translate(
        offset: Offset(0, d.maxHeight * controller.value),
        child: child,
      ),
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onVerticalDragUpdate: (e) {
          if (!closing && atTop) controller.value += e.delta.dy / d.maxHeight;
        },
        onVerticalDragCancel: () {
          if (!closing) settle(0);
        },
        onVerticalDragEnd: (e) {
          if (closing) return;
          if (controller.value > .25 ||
              (atTop && (e.primaryVelocity ?? 0) > 700)) {
            close();
          } else {
            settle(0);
          }
        },
        child: Material(
          color: c.colors.surface,
          child: PrimaryScrollController(
            controller: scroll,
            child: widget.child,
          ),
        ),
      ),
    ),
  );
}
