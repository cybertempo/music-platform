part of '../ui.dart';

Widget _transport(BuildContext c, Luma l, Playback p) => Wrap(
  alignment: WrapAlignment.center,
  crossAxisAlignment: WrapCrossAlignment.center,
  spacing: c.tokens.spaceM,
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
    l.parts.playButton(c, l, p),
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
);
