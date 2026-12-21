part of '../ui.dart';

Widget _endControl(BuildContext c, Luma l, QueueView q) {
  const names = ['Stop', 'Continue radio', 'Play fallback playlist'];
  return watch(
    l.api.library,
    (lib) => Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text('When the queue ends', style: c.detail),
        for (final mode in EndBehaviour.values)
          ListTile(
            leading: Icon(
              q.endBehaviour == mode
                  ? Icons.radio_button_checked
                  : Icons.radio_button_off,
            ),
            selected: q.endBehaviour == mode,
            title: Text(names[mode.index]),
            subtitle: mode == EndBehaviour.playFallbackPlaylist
                ? Text(
                    lib.playlists
                            .where((p) => p.playlistId == q.playlistId)
                            .firstOrNull
                            ?.title ??
                        'Choose playlist',
                  )
                : null,
            onTap: () async {
              String? id;
              if (mode == EndBehaviour.playFallbackPlaylist) {
                id = await showDialog<String>(
                  context: c,
                  builder: (ctx) => SimpleDialog(
                    title: const Text('Choose playlist'),
                    children: [
                      if (lib.playlists.isEmpty) const Text('No playlists yet'),
                      for (final p in lib.playlists)
                        SimpleDialogOption(
                          onPressed: () => Navigator.pop(ctx, p.playlistId),
                          child: Text(p.title),
                        ),
                    ],
                  ),
                );
                if (id == null || !c.mounted) return;
              }
              send(
                c,
                l.cmd.setEndBehaviour(
                  commandId: l.id,
                  expectedRevision: q.revision,
                  behaviour: mode,
                  playlistId: id,
                ),
              );
            },
          ),
      ],
    ),
  );
}
