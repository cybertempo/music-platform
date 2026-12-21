part of '../ui.dart';

Widget _volume(BuildContext c, Luma l, Playback p) => Row(
  children: [
    Icon(Icons.volume_up),
    Expanded(
      child: Semantics(
        label: 'Volume',
        child: DraftSlider(
          integer: true,
          format: (v) => '${v.round()} percent',
          value: p.volume.toDouble(),
          max: 100,
          commit: (v) => l.cmd.setVolume(commandId: l.id, volume: v.round()),
        ),
      ),
    ),
  ],
);
