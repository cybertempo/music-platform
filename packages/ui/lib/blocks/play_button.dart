part of '../ui.dart';

Widget _playButton(BuildContext c, Luma l, Playback p, {bool compact = false}) {
  if (p.status == Status.error && p.track != null)
    return compact
        ? action('Retry', Icons.refresh, () => _retry(c, l, p))
        : FilledButton.icon(
            label: const Text('Retry'),
            onPressed: () => _retry(c, l, p),
            icon: const Icon(Icons.refresh),
          );
  final busy = p.status == Status.loading || p.status == Status.buffering;
  final playing = p.status == Status.playing;
  final button = compact ? IconButton.new : IconButton.filled;
  return button(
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
        ? SizedBox.square(
            dimension: c.tokens.spinnerSize,
            child: CircularProgressIndicator(
              semanticsLabel: _displayLabel(p.status.name),
              strokeWidth: c.tokens.spinnerStroke,
            ),
          )
        : Icon(playing ? Icons.pause : Icons.play_arrow),
  );
}
