part of '../ui.dart';

class _QueuePicker extends StatefulWidget {
  const _QueuePicker(this.l, this.entry);
  final Luma l;
  final String entry;
  @override
  State<_QueuePicker> createState() => _QueuePickerState();
}

class _QueuePickerState extends State<_QueuePicker> {
  Luma get l => widget.l;
  String query = '';
  final selected = <String>{};
  bool pending = false;

  Future<void> insert() async {
    if (pending || selected.isEmpty) return;
    setState(() => pending = true);
    final ok = await send(
      context,
      l.cmd.insertAfter(
        commandId: l.id,
        entryId: widget.entry,
        expectedRevision: l.api.queue.current.revision,
        trackIds: selected.toList(),
      ),
    );
    if (!mounted) return;
    setState(() => pending = false);
    if (ok) _finishedPicker(context, 'Added to queue');
  }

  Future<void> collection(String kind, String id) async {
    if (pending) return;
    setState(() => pending = true);
    final reply = await l.cmd.addCollectionToQueue(
      commandId: l.id,
      kind: kind,
      id: id,
      afterEntryId: widget.entry,
    );
    if (!mounted) return;
    setState(() => pending = false);
    if (reply is Rejected) {
      if (reply.reason != ErrorCode.cancelled)
        notice(context, explain(reply.reason));
      return;
    }
    _finishedPicker(context, 'Added to queue');
  }

  @override
  Widget build(BuildContext c) => Padding(
    padding: _pagePadding(c),
    child: Column(
      children: [
        top(c, 'Add after this'),
        TextField(
          decoration: InputDecoration(
            hintText: 'Search songs, albums or playlists',
            prefixIcon: const Icon(Icons.search),
            border: OutlineInputBorder(
              borderRadius: BorderRadius.circular(c.tokens.searchRadius),
            ),
          ),
          onChanged: (v) {
            setState(() => query = v.trim());
            if (query.isNotEmpty)
              send(c, l.cmd.search(commandId: l.id, query: query));
          },
        ),
        if (pending)
          const LinearProgressIndicator(semanticsLabel: 'Adding to queue'),
        Expanded(
          child: watch(
            l.api.library,
            (lib) => watch(l.api.search, (s) {
              final searching = query.isNotEmpty;
              if (searching && (s.loading || s.query.trim() != query))
                return const Center(child: CircularProgressIndicator());
              final songs = searching
                  ? [
                      for (final g in s.groups) ...[
                        g.primary,
                        for (final v in g.versions)
                          if (v.track.trackId != g.primary.trackId) v.track,
                      ],
                      for (final m in s.items)
                        if (m.kind == MediaKind.track && m.track != null)
                          m.track!,
                    ]
                  : lib.likedSongs;
              final collections = searching
                  ? [
                      for (final m in s.items)
                        if (m.kind == MediaKind.album ||
                            m.kind == MediaKind.playlist)
                          (m.kind.name, m.id, m.title),
                    ]
                  : [
                      for (final p in lib.playlists)
                        if (p.playlistId != offlineLibraryId)
                          ('playlist', p.playlistId, p.title),
                    ];
              if (songs.isEmpty && collections.isEmpty)
                return Center(
                  child: Text(
                    searching ? 'No matches' : 'Search to find music.',
                  ),
                );
              return ListView.builder(
                itemCount: songs.length + collections.length,
                itemBuilder: (ctx, i) {
                  if (i < songs.length) {
                    final t = songs[i];
                    return Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        if (i == 0 && !searching)
                          _sectionHeading(c, 'Liked songs'),
                        CheckboxListTile(
                          contentPadding: EdgeInsets.zero,
                          title: Text(t.title),
                          subtitle: Text(
                            [
                              t.artists.map((a) => a.name).join(', '),
                              if (searching && t.versionLabel.isNotEmpty)
                                t.versionLabel,
                            ].join(' · '),
                          ),
                          value: selected.contains(t.trackId),
                          onChanged:
                              pending ||
                                  t.availability == Availability.unavailable
                              ? null
                              : (v) => setState(() {
                                  if (v == true) {
                                    selected.add(t.trackId);
                                  } else {
                                    selected.remove(t.trackId);
                                  }
                                }),
                        ),
                      ],
                    );
                  }
                  final (kind, id, title) = collections[i - songs.length];
                  return Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      if (i == songs.length && !searching)
                        _sectionHeading(c, 'Your playlists'),
                      ListTile(
                        leading: Icon(
                          kind == 'album' ? Icons.album : Icons.queue_music,
                        ),
                        title: Text(title),
                        subtitle: Text(_displayLabel(kind)),
                        onTap: pending ? null : () => collection(kind, id),
                      ),
                    ],
                  );
                },
              );
            }),
          ),
        ),
        if (selected.isNotEmpty)
          FilledButton(
            onPressed: pending ? null : insert,
            child: Text('Add selected (${selected.length})'),
          ),
      ],
    ),
  );
}
