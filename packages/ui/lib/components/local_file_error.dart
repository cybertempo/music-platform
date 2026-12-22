part of '../ui.dart';

Widget _localFileError(BuildContext c, Luma l) =>
    watch(l.api.localFolders, (folders) {
      final only = folders.length == 1 ? folders.single : null;
      void rescan(String folderId) =>
          send(c, l.cmd.rescanLocalFolder(commandId: l.id, folderId: folderId));
      return Column(
        children: [
          Semantics(
            liveRegion: true,
            child: Text(
              'This file was moved or deleted.',
              style: TextStyle(color: c.colors.error),
            ),
          ),
          if (folders.length > 1)
            PopupMenuButton<String>(
              tooltip: 'Choose folder to rescan',
              onSelected: rescan,
              itemBuilder: (_) => [
                for (final folder in folders)
                  PopupMenuItem(
                    value: folder.folderId,
                    enabled: !folder.scanning,
                    child: Text(folder.displayLabel),
                  ),
              ],
              child: const ListTile(
                leading: Icon(Icons.refresh),
                title: Text('Rescan'),
                trailing: Icon(Icons.arrow_drop_down),
              ),
            )
          else
            TextButton.icon(
              onPressed: only == null || only.scanning
                  ? null
                  : () => rescan(only.folderId),
              icon: const Icon(Icons.refresh),
              label: Text(only?.scanning == true ? 'Scanning…' : 'Rescan'),
            ),
          if (folders.isEmpty)
            Text('No music folder available to rescan.', style: c.detail),
        ],
      );
    });
