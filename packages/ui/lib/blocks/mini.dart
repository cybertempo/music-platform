part of '../ui.dart';

Widget mini(BuildContext c, Luma l) => watch(
  l.api.playback,
  (p) => Material(
    color: c.colors.surfaceContainer,
    borderRadius: BorderRadius.circular(c.tokens.miniRadius),
    child: Padding(
      padding: EdgeInsets.symmetric(horizontal: c.tokens.spaceM),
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
                  l.parts.playButton(c, l, p),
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
