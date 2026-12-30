part of '../ui.dart';

Future<String?> _playlistText(
  BuildContext c,
  String title, {
  String initial = '',
  bool empty = false,
  String submit = 'Save',
}) {
  String draft = initial;
  return showDialog<String>(
    context: c,
    builder: (ctx) => StatefulBuilder(
      builder: (d, refresh) {
        void save() {
          if (empty || draft.trim().isNotEmpty) Navigator.pop(d, draft.trim());
        }

        return AlertDialog(
          title: Text(title),
          content: TextFormField(
            initialValue: initial,
            autofocus: true,
            maxLines: empty ? 3 : 1,
            onChanged: (v) => refresh(() => draft = v),
            onFieldSubmitted: (_) => save(),
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(d),
              child: const Text('Cancel'),
            ),
            FilledButton(
              onPressed: !empty && draft.trim().isEmpty ? null : save,
              child: Text(submit),
            ),
          ],
        );
      },
    ),
  );
}

ScaffoldMessengerState _appMessenger(BuildContext c) =>
    ScaffoldMessenger.maybeOf(Navigator.of(c).context) ??
    ScaffoldMessenger.of(c);

void _finishedPicker(BuildContext c, String message) {
  final messenger = _appMessenger(c);
  if (ModalRoute.isCurrentOf(c) == true && Navigator.canPop(c))
    Navigator.pop(c);
  messenger
    ..hideCurrentSnackBar()
    ..showSnackBar(SnackBar(content: Text(message)));
}

Widget _playlistPicker(Luma l, TrackView t) => Builder(
  builder: (c) {
    Future<void> add(Playlist? p) async {
      String? id = p?.playlistId, name = p?.title;
      if (p == null) {
        name = await _playlistText(c, 'Playlist name', submit: 'Create');
        if (name == null || !c.mounted) return;
        final reply = await l.cmd.createPlaylist(commandId: l.id, name: name);
        if (!c.mounted) return;
        if (reply is Rejected) {
          notice(c, explain(reply.reason));
          return;
        }
        id = (reply as Ack).createdId;
      }
      if (id == null) {
        notice(c, 'Could not open the playlist.');
        return;
      }
      if (await send(
            c,
            l.cmd.addToPlaylist(
              commandId: l.id,
              id: id,
              expectedRevision: p?.revision ?? 0,
              trackIds: [t.trackId],
            ),
          ) &&
          c.mounted)
        _finishedPicker(c, 'Added to $name');
    }

    return watch(l.api.library, (v) {
      final lists = v.playlists
          .where((p) => p.editable && p.playlistId != offlineLibraryId)
          .toList();
      return _lazyRows(
        padding: _pagePadding(c),
        header: [
          top(c, 'Add to playlist'),
          ListTile(
            leading: const Icon(Icons.add),
            title: const Text('New playlist'),
            onTap: () => add(null),
          ),
        ],
        count: lists.length,
        row: (_, i) => ListTile(
          key: ValueKey(lists[i].playlistId),
          title: Text(lists[i].title),
          onTap: () => add(lists[i]),
        ),
      );
    });
  },
);

bool _playlistActionsEnabled(Luma l) =>
    l.supports(UiCapability.queuePoints) ||
    l.supports(UiCapability.linkedPlaylists);
Future<void> _addCollection(
  BuildContext c,
  Luma l,
  String id, {
  String kind = 'playlist',
  String? after,
}) async {
  final messenger = _appMessenger(c);
  messenger.removeCurrentSnackBar();
  messenger.showSnackBar(
    const SnackBar(
      duration: Duration(minutes: 1),
      content: Row(
        children: [
          SizedBox.square(
            dimension: 18,
            child: CircularProgressIndicator(strokeWidth: 2),
          ),
          SizedBox(width: 12),
          Expanded(child: Text('Adding to queue…')),
        ],
      ),
    ),
  );
  final reply = await l.cmd.addCollectionToQueue(
    commandId: l.id,
    kind: kind,
    id: id,
    afterEntryId: after,
  );
  if (!messenger.mounted) return;
  messenger.hideCurrentSnackBar();
  if (reply is Rejected) {
    if (reply.reason != ErrorCode.cancelled)
      messenger.showSnackBar(SnackBar(content: Text(explain(reply.reason))));
    return;
  }
  messenger.showSnackBar(const SnackBar(content: Text('Added to queue')));
}

List<_Option> _playlistActions(BuildContext c, Luma l, String id) => [
  if (l.supports(UiCapability.queuePoints))
    _Option('Add to queue', Icons.queue_music, () => _addCollection(c, l, id)),
  if (l.supports(UiCapability.linkedPlaylists))
    _Option(
      'Play after the queue',
      Icons.link,
      () => _confirm(
        c,
        l.cmd.linkPlaylist(commandId: l.id, playlistId: id),
        'Playlist linked',
      ),
    ),
];

Widget _playlistMenu(Luma l, String id, String name) => Builder(
  builder: (c) => action(
    'More options for $name',
    Icons.more_vert,
    () => _options(c, name, _playlistActions(c, l, id)),
  ),
);
