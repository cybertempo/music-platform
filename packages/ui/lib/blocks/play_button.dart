part of '../ui.dart';

Widget _playButton(BuildContext c, Luma l, Playback p) {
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
        ? SizedBox.square(
            dimension: c.tokens.spinnerSize,
            child: CircularProgressIndicator(
              strokeWidth: c.tokens.spinnerStroke,
            ),
          )
        : Icon(playing ? Icons.pause : Icons.play_arrow),
  );
}
