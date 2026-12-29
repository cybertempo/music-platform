part of '../ui.dart';

class _Position extends StatefulWidget {
  const _Position({
    super.key,
    required this.p,
    required this.l,
    this.compact = false,
  });
  final bool compact;
  final Playback p;
  final Luma l;
  @override
  State<_Position> createState() => _PositionState();
}

class _PositionState extends State<_Position>
    with SingleTickerProviderStateMixin {
  late final Ticker ticker = createTicker((t) {
    if (t - last >= context.tokens.tick) {
      last = t;
      setState(() {});
    }
  });
  Duration last = Duration.zero;
  double? draft;
  int? ackAt;
  bool pending = false;
  int generation = 0;
  VoidCallback? stopClock;
  void sync() {
    final playing = widget.p.status == Status.playing;
    if (playing && widget.compact) {
      stopClock ??= Stream<int>.periodic(
        const Duration(seconds: 1),
        (i) => i,
      ).listen((_) => setState(() {})).cancel;
    } else {
      stopClock?.call();
      stopClock = null;
    }
    if (playing && !widget.compact) {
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
    sync();
  }

  @override
  void didUpdateWidget(_Position old) {
    super.didUpdateWidget(old);
    if (pending &&
        ((widget.p.positionMs - draft!).abs() <= 250 ||
            (ackAt != null && widget.p.sampledAt > ackAt!))) {
      draft = null;
      pending = false;
      ackAt = null;
    }
    sync();
  }

  @override
  void dispose() {
    stopClock?.call();
    ticker.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final p = widget.p;
    final ms =
        draft ??
        (p.positionMs +
                (p.status == Status.playing
                    ? DateTime.now().millisecondsSinceEpoch - p.sampledAt
                    : 0))
            .clamp(0, p.durationMs)
            .toDouble();
    if (widget.compact)
      return LinearProgressIndicator(
        minHeight: LumaTokens.miniProgressHeight,
        value: p.durationMs > 0 ? ms / p.durationMs : 0,
      );
    return Column(
      children: [
        Semantics(
          label: "Playback position",
          child: GestureDetector(
            onVerticalDragUpdate: (_) {},
            child: Slider(
              value: ms.clamp(0, p.durationMs.toDouble()),
              max: p.durationMs.toDouble(),
              semanticFormatterCallback: (v) => timeLabel(v.round()),
              onChanged: (v) => setState(() {
                generation++;
                pending = false;
                ackAt = null;
                draft = v;
              }),
              onChangeEnd: (v) async {
                final token = ++generation;
                pending = true;
                ackAt = null;
                final accepted = await send(
                  context,
                  widget.l.cmd.seek(commandId: widget.l.id, ms: v.round()),
                );
                if (!mounted || token != generation || !pending) return;
                if (accepted) {
                  ackAt = DateTime.now().millisecondsSinceEpoch;
                } else
                  setState(() {
                    draft = null;
                    pending = false;
                    ackAt = null;
                  });
              },
            ),
          ),
        ),
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: [
            Text(timeLabel(ms.round()), style: context.detail),
            Text(timeLabel(p.durationMs), style: context.detail),
          ],
        ),
      ],
    );
  }
}
