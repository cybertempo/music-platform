part of '../ui.dart';

Widget playButton(BuildContext c, Luma l, Playback p) {
  final busy = p.status == Status.loading || p.status == Status.buffering;
  final playing = p.status == Status.playing;
  return IconButton.filled(
    tooltip: busy
        ? p.status.name
        : playing
        ? 'Pause'
        : 'Play',
    onPressed: busy || p.track == null
        ? null
        : () => send(
            c,
            playing
                ? l.cmd.pause(commandId: l.id)
                : l.cmd.resume(commandId: l.id),
          ),
    icon: busy
        ? const SizedBox.square(
            dimension: 22,
            child: CircularProgressIndicator(strokeWidth: 2),
          )
        : Icon(playing ? Icons.pause : Icons.play_arrow),
  );
}

Widget mini(BuildContext c, Luma l) => watch(
  l.api.playback,
  (p) => Material(
    color: c.colors.surfaceContainer,
    borderRadius: BorderRadius.circular(14),
    child: Padding(
      padding: const EdgeInsets.symmetric(horizontal: 10),
      child: p.track == null
          ? const Text('Nothing playing')
          : songRow(
              c,
              l,
              p.track!,
              onTap: () => _open(c, Slot.player),
              trailing: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  playButton(c, l, p),
                  if (!c.large)
                    action(
                      'Next',
                      Icons.skip_next,
                      () => send(c, l.cmd.next(commandId: l.id)),
                    ),
                ],
              ),
            ),
    ),
  ),
);
Widget player(BuildContext c, Luma l) => watch(l.api.playback, (p) {
  final t = p.track;
  if (t == null) return const Center(child: Text('Choose a song to play'));
  return LayoutBuilder(
    builder: (c, d) {
      final w = (d.maxWidth - 60).clamp(60.0, 320.0);
      return Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 490),
          child: ListView(
            padding: const EdgeInsets.all(18),
            children: [
              Row(
                mainAxisAlignment: MainAxisAlignment.center,
                children: [
                  const Icon(Icons.headphones_outlined, size: 18),
                  const SizedBox(width: 8),
                  Flexible(child: Text(p.outputRouteName, style: c.detail)),
                ],
              ),
              gap,
              Center(child: cover(l, t, w)),
              gap,
              info(c, t, big: true),
              Text('${t.album} · ${t.sourceLabel}', style: c.detail),
              gap,
              if (p.errorCode != null)
                Text(
                  explain(p.errorCode!),
                  style: TextStyle(color: c.colors.error),
                ),
              _Position(key: ValueKey(p.entryId), p: p, l: l),
              Wrap(
                alignment: WrapAlignment.center,
                crossAxisAlignment: WrapCrossAlignment.center,
                spacing: 10,
                children: [
                  action(
                    'Back ten seconds',
                    Icons.replay_10,
                    () => send(c, l.cmd.seekBy(commandId: l.id, ms: -10000)),
                  ),
                  action(
                    'Previous',
                    Icons.skip_previous_rounded,
                    () => send(c, l.cmd.previous(commandId: l.id)),
                  ),
                  playButton(c, l, p),
                  action(
                    'Next',
                    Icons.skip_next_rounded,
                    () => send(c, l.cmd.next(commandId: l.id)),
                  ),
                  action(
                    'Forward ten seconds',
                    Icons.forward_10,
                    () => send(c, l.cmd.seekBy(commandId: l.id, ms: 10000)),
                  ),
                ],
              ),
              gap,
              Row(
                children: [
                  const Icon(Icons.volume_up),
                  Expanded(
                    child: Slider(
                      value: p.volume.toDouble(),
                      max: 100,
                      onChanged: (v) => send(
                        c,
                        l.cmd.setVolume(commandId: l.id, volume: v.round()),
                      ),
                    ),
                  ),
                ],
              ),
              Wrap(
                alignment: WrapAlignment.spaceEvenly,
                children: [
                  TextButton.icon(
                    onPressed: () => _open(c, Slot.queue),
                    icon: const Icon(Icons.queue_music),
                    label: const Text('Queue'),
                  ),
                  TextButton.icon(
                    onPressed: null,
                    icon: const Icon(Icons.equalizer),
                    label: Text('Equalizer', style: c.detail),
                  ),
                ],
              ),
            ],
          ),
        ),
      );
    },
  );
});

class _Position extends StatefulWidget {
  const _Position({super.key, required this.p, required this.l});
  final Playback p;
  final Luma l;
  @override
  State<_Position> createState() => _PositionState();
}

class _PositionState extends State<_Position>
    with SingleTickerProviderStateMixin {
  late final Ticker ticker = createTicker((t) {
    if (t - last >= const Duration(milliseconds: 100)) {
      last = t;
      setState(() {});
    }
  });
  Duration last = Duration.zero;
  double? draft;
  void sync() {
    if (widget.p.status == Status.playing) {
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
    sync();
  }

  @override
  void dispose() {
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
                    ? DateTime.now().difference(p.sampledAt).inMilliseconds
                    : 0))
            .clamp(0, p.durationMs)
            .toDouble();
    return Column(
      children: [
        Slider(
          value: ms,
          max: p.durationMs.toDouble(),
          semanticFormatterCallback: (v) => timeLabel(v.round()),
          onChanged: (v) => setState(() => draft = v),
          onChangeEnd: (v) {
            setState(() => draft = null);
            send(
              context,
              widget.l.cmd.seek(commandId: widget.l.id, ms: v.round()),
            );
          },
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
