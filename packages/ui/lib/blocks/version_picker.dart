part of '../ui.dart';

Widget _versionPicker(BuildContext c, Luma l, TrackView t, VersionKind kind) =>
    Semantics(
      container: true,
      explicitChildNodes: true,
      label: "Version picker",
      value: "${kind.name} · ${t.versionLabel}",
      child: songRow(
        c,
        l,
        t,
        extra: t.reason ?? '${t.sourceLabel} · ${t.versionLabel}',
        onTap: t.availability == Availability.unavailable
            ? null
            : () => send(c, l.cmd.play(commandId: l.id, trackId: t.trackId)),
        trailing: action(
          'Play next · ${t.title}',
          Icons.playlist_play,
          () => send(
            c,
            l.cmd.playNext(
              commandId: l.id,
              trackId: t.trackId,
              expectedRevision: l.api.queue.current.revision,
            ),
          ),
        ),
      ),
    );
