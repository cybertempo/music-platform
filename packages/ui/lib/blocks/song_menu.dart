part of '../ui.dart';

Widget _moreSong(Luma l, TrackView t, {Entry? entry}) => Builder(
  builder: (anchor) => IconButton(
    tooltip: 'More options for ${t.title}',
    icon: const Icon(Icons.more_vert),
    constraints: const BoxConstraints.tightFor(width: 48, height: 48),
    onPressed: () => l.parts.songMenu(anchor, l, t, entry: entry),
  ),
);

Widget _heart(BuildContext c) => Icon(
  Icons.favorite,
  color: c.colors.primary,
  size: 16,
  semanticLabel: 'Liked',
);

Future<void> _confirm(
  BuildContext c,
  Future<Reply> reply,
  String message,
) async {
  if (await send(c, reply) && c.mounted) notice(c, message);
}

class _Option {
  const _Option(this.name, this.icon, this.run, [this.hint]);
  final String name;
  final IconData icon;
  final VoidCallback run;
  final String? hint;
}

Future<void> _options(BuildContext c, String title, List<_Option> items) async {
  final heading = Text(title, style: c.headline);
  Widget tile(_Option item, [VoidCallback? tap]) => ListTile(
    contentPadding: const EdgeInsets.symmetric(horizontal: 20),
    leading: Icon(item.icon),
    title: Text(item.name),
    subtitle: item.hint == null ? null : Text(item.hint!),
    onTap: tap,
  );
  final _Option? choice;
  if (MediaQuery.sizeOf(c).width >= c.tokens.desktop) {
    final box = c.findRenderObject()! as RenderBox;
    final overlay =
        Navigator.of(c).overlay!.context.findRenderObject()! as RenderBox;
    choice = await showMenu<_Option>(
      context: c,
      position: RelativeRect.fromRect(
        box.localToGlobal(Offset.zero, ancestor: overlay) & box.size,
        Offset.zero & overlay.size,
      ),
      items: [
        PopupMenuItem(enabled: false, child: heading),
        for (final item in items)
          PopupMenuItem(
            value: item,
            padding: EdgeInsets.zero,
            child: tile(item),
          ),
      ],
    );
  } else {
    choice = await showModalBottomSheet<_Option>(
      context: c,
      showDragHandle: true,
      isScrollControlled: true,
      useSafeArea: true,
      builder: (ctx) => SafeArea(
        child: ListView(
          shrinkWrap: true,
          children: [
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 20),
              child: heading,
            ),
            for (final item in items)
              tile(item, () => Navigator.pop(ctx, item)),
          ],
        ),
      ),
    );
  }

  if (choice != null) choice.run();
}

Future<void> _showSongMenu(
  BuildContext c,
  Luma l,
  TrackView t, {
  Entry? entry,
}) async {
  final host = Scaffold.of(c).context;
  final id = t.trackId;
  final disliked = l.api.dislikedTracks.current.contains(id);
  final blocks = l.api.blocks.current;
  final block =
      blocks
          is Supported<List<({String blockId, String target, int createdAt})>>
      ? blocks.value.where((b) => b.target == id).firstOrNull
      : null;
  int revision() => l.api.queue.current.revision;
  final items = <_Option>[
    if (entry != null)
      ..._queueOptionsFor(host, l, entry)
    else if (t.availability != Availability.unavailable) ...[
      _Option(
        'Play next',
        Icons.playlist_play,
        () => _confirm(
          host,
          l.cmd.playNext(
            commandId: l.id,
            trackId: id,
            expectedRevision: revision(),
          ),
          'Plays next',
        ),
      ),
      _Option(
        'Add to queue',
        Icons.queue_music,
        () => _confirm(
          host,
          l.cmd.addToQueue(
            commandId: l.id,
            trackIds: [id],
            expectedRevision: revision(),
          ),
          'Added to queue',
        ),
      ),
    ],
    if (l.supports(UiCapability.createPlaylist))
      _Option(
        'Add to playlist…',
        Icons.playlist_add,
        () => _sheet(host, l.parts.playlistPicker(l, t)),
      ),
    _Option(
      t.liked ? 'Unlike' : 'Like',
      t.liked ? Icons.favorite : Icons.favorite_border,
      () => _confirm(
        host,
        t.liked
            ? l.cmd.unlike(commandId: l.id, trackId: id)
            : l.cmd.like(commandId: l.id, trackId: id),
        t.liked ? 'Removed from liked songs' : 'Liked',
      ),
    ),
    if (l.supports(UiCapability.dislikes))
      _Option(
        disliked ? 'Remove dislike' : 'Dislike',
        disliked ? Icons.thumb_down : Icons.thumb_down_outlined,
        () => _confirm(
          host,
          disliked
              ? l.cmd.undislike(commandId: l.id, trackId: id)
              : l.cmd.dislike(commandId: l.id, trackId: id),
          disliked ? 'Dislike removed' : 'Disliked',
        ),
      ),
    _Option(
      block == null ? "Don't recommend" : "Allow recommending",
      Icons.not_interested,
      () => _confirm(
        host,
        block == null
            ? l.cmd.blockTrack(commandId: l.id, trackId: id)
            : l.cmd.unblock(commandId: l.id, blockId: block.blockId),
        block == null ? "Won't be suggested again" : "Recommendations allowed",
      ),
    ),
    if (entry != null)
      _Option(
        entry.pinned ? 'Unpin' : 'Pin',
        Icons.push_pin_outlined,
        () => send(
          host,
          l.cmd.pinEntry(
            commandId: l.id,
            expectedRevision: revision(),
            entryId: entry.entryId,
            on: !entry.pinned,
          ),
        ),
        entry.pinned ? null : 'Stays when suggestions change',
      ),
    _Option(
      'Song details',
      Icons.info_outline,
      () => _sheet(host, songDetails(l, t)),
    ),
    if (entry != null)
      _Option(
        'Remove from queue',
        Icons.remove_circle_outline,
        () => send(
          host,
          l.cmd.remove(
            commandId: l.id,
            expectedRevision: revision(),
            entryId: entry.entryId,
          ),
        ),
      ),
  ];
  await _options(c, t.title, [
    for (final item in items)
      _Option(item.name, item.icon, () {
        if (host.mounted) item.run();
      }, item.hint),
  ]);
}
