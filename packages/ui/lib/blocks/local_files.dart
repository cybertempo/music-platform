part of '../ui.dart';

Widget localFilesPage(BuildContext c, Luma l) => _LocalFiles(l);

class _LocalFiles extends StatefulWidget {
  const _LocalFiles(this.l);
  final Luma l;
  @override
  State<_LocalFiles> createState() => _LocalFilesState();
}

class _LocalFilesState extends State<_LocalFiles> {
  bool denied = false;
  bool busy = false;
  Luma get l => widget.l;

  Future<void> run(
    Future<Reply> Function() command, {
    bool picker = false,
  }) async {
    if (busy) return;
    setState(() => busy = true);
    try {
      final reply = await command();
      if (!mounted) return;
      if (reply is Rejected) {
        if (reply.reason == ErrorCode.permission_needed) {
          denied = true;
        } else if (reply.reason != ErrorCode.cancelled) {
          notice(context, explain(reply.reason));
        }
      } else if (picker) {
        denied = false;
      }
    } finally {
      if (mounted) setState(() => busy = false);
    }
  }

  Future<void> remove(LocalFolder folder) async {
    final ok = await showDialog<bool>(
      context: context,
      builder: (c) => AlertDialog(
        title: Text('Remove ${folder.displayLabel}?'),
        content: const Text(
          'This removes the folder from your library. The files stay on your device.',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(c, false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(c, true),
            child: const Text('Remove folder'),
          ),
        ],
      ),
    );
    if (mounted && ok == true)
      await run(
        () =>
            l.cmd.removeLocalFolder(commandId: l.id, folderId: folder.folderId),
      );
  }

  Widget folderRow(BuildContext c, LocalFolder folder) {
    final progress = folder.progress.clamp(0.0, 1.0);
    return Card(
      key: ValueKey(folder.folderId),
      child: Padding(
        padding: EdgeInsets.all(c.tokens.spaceM),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(folder.displayLabel, style: Theme.of(c).textTheme.titleMedium),
            Text(
              folder.trackCount == 1 ? '1 song' : '${folder.trackCount} songs',
              style: c.detail,
            ),
            if (folder.scanning) ...[
              Text('Scanning… ${(progress * 100).round()}%'),
              LinearProgressIndicator(value: progress),
            ],
            for (final error in folder.errors)
              Text(switch (error) {
                'permission_needed' => 'Music access required.',
                'folder_not_found' => 'Folder not found.',
                _ when error.startsWith('unreadable_files:') =>
                  'Unreadable files · ${int.tryParse(error.split(':').last) ?? "unknown"}',
                _ => 'Could not scan this folder.',
              }, style: TextStyle(color: c.colors.error)),
            Wrap(
              children: [
                TextButton.icon(
                  onPressed: busy || folder.scanning
                      ? null
                      : () => run(
                          () => l.cmd.rescanLocalFolder(
                            commandId: l.id,
                            folderId: folder.folderId,
                          ),
                        ),
                  icon: const Icon(Icons.refresh),
                  label: const Text('Rescan'),
                ),
                TextButton(
                  onPressed: busy || folder.scanning
                      ? null
                      : () => remove(folder),
                  child: const Text('Remove'),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext c) => watch(
    l.api.localFolders,
    (folders) => watch(l.api.library, (library) {
      final tracks = library.localFiles;
      final needsAccess =
          denied || folders.any((x) => x.errors.contains('permission_needed'));
      return _lazyRows(
        padding: EdgeInsets.all(c.tokens.spaceL),
        header: [
          top(c, 'Local files'),
          c.gap,
          Text(
            'Add a music folder, then find its songs in Search under On this device.',
            style: c.detail,
          ),
          c.gap,
          FilledButton.icon(
            onPressed: busy
                ? null
                : () => run(
                    () => l.cmd.addLocalFolder(commandId: l.id),
                    picker: true,
                  ),
            icon: const Icon(Icons.create_new_folder_outlined),
            label: const Text('Add folder'),
          ),
          if (needsAccess) ...[
            c.gap,
            const Text(
              'Allow music and audio access in Android settings, then try again.',
            ),
            OutlinedButton(
              onPressed: busy
                  ? null
                  : () => run(
                      () => l.cmd.openSystemSetting(
                        commandId: l.id,
                        setting: 'localFiles',
                      ),
                    ),
              child: const Text('Allow music access'),
            ),
          ],
          c.gap,
        ],
        count: folders.length + tracks.length,
        row: (ctx, i) {
          if (i < folders.length) return folderRow(ctx, folders[i]);
          final track = tracks[i - folders.length];
          return KeyedSubtree(
            key: ValueKey(('local', track.trackId)),
            child: songRow(
              ctx,
              l,
              track,
              onTap: () => send(
                ctx,
                l.cmd.play(commandId: l.id, trackId: track.trackId),
              ),
            ),
          );
        },
      );
    }),
  );
}
