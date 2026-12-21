part of '../ui.dart';

Widget _volume(BuildContext c, Luma l, Playback p) => Row(
  children: [
    Icon(Icons.volume_up),
    Expanded(
      child: Semantics(
        label: 'Volume',
        child: Slider(
          semanticFormatterCallback: (v) => '${v.round()} percent',
          value: p.volume.toDouble(),
          max: 100,
          onChanged: (v) =>
              send(c, l.cmd.setVolume(commandId: l.id, volume: v.round())),
        ),
      ),
    ),
  ],
);
