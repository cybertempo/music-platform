part of '../ui.dart';

Widget searchPage(BuildContext c, Luma l) => _Search(l);

class _Search extends StatefulWidget {
  const _Search(this.luma);
  final Luma luma;
  @override
  State<_Search> createState() => _SearchState();
}

class _SearchState extends State<_Search> {
  late final input = TextEditingController(
    text: widget.luma.api.search.current.query,
  );
  @override
  void dispose() {
    input.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext c) {
    final l = widget.luma;
    void search(String q) => send(
      c,
      l.cmd.search(commandId: l.id, query: q, kind: l.api.search.current.kind),
    );
    return Padding(
      padding: _pagePadding(c),
      child: Column(
        children: [
          top(c, 'Search', settings: l),
          c.gap,
          TextFormField(
            controller: input,
            decoration: InputDecoration(
              prefixIcon: Icon(Icons.search),
              hintText: 'Songs, artists or albums',
              border: OutlineInputBorder(
                borderRadius: BorderRadius.all(
                  Radius.circular(c.tokens.searchRadius),
                ),
              ),
            ),
            textInputAction: TextInputAction.search,
            onFieldSubmitted: search,
            onChanged: search,
          ),
          c.gap,
          Expanded(
            child: watch(l.api.search, (s) {
              if (input.text.trim().isEmpty)
                return watch(
                  l.api.recentSearches,
                  (recent) => ListView(
                    children: [
                      if (recent.isEmpty)
                        Text(
                          'Search by song, artist or album to get started.',
                          style: c.detail,
                        )
                      else ...[
                        Text('Recent searches', style: c.detail),
                        for (final q in recent)
                          ListTile(
                            leading: const Icon(Icons.history),
                            title: Text(q),
                            onTap: () {
                              input.value = TextEditingValue(
                                text: q,
                                selection: TextSelection.collapsed(
                                  offset: q.length,
                                ),
                              );
                              search(q);
                            },
                          ),
                      ],
                    ],
                  ),
                );
              if (s.loading)
                return const Center(
                  child: CircularProgressIndicator(semanticsLabel: 'Searching'),
                );
              return _lazyRows(
                padding: EdgeInsets.zero,
                header: [
                  SingleChildScrollView(
                    scrollDirection: Axis.horizontal,
                    child: Row(
                      spacing: c.tokens.spaceS,
                      children: [
                        for (final k in SearchKind.values)
                          ChoiceChip(
                            label: Text(_displayLabel(k.name)),
                            selected: k == s.kind,
                            onSelected: (_) => send(
                              c,
                              l.cmd.search(
                                commandId: l.id,
                                query: s.query,
                                kind: k,
                              ),
                            ),
                          ),
                      ],
                    ),
                  ),
                  const SizedBox(height: LumaTokens.headingGap),
                  for (final src in s.sources)
                    if (!src.browsingUp || !src.audioUp)
                      Text(
                        '${src.source} · ${_sourceSummary(c, src)}',
                        style: c.detail,
                      ),
                  Text(switch (s.kind) {
                    SearchKind.albums ||
                    SearchKind.artists ||
                    SearchKind.playlists =>
                      s.items.length == 1
                          ? '1 ${s.kind.name.substring(0, s.kind.name.length - 1)}'
                          : '${s.items.length} ${s.kind.name}',
                    _ =>
                      '${s.groups.length} ${s.groups.length == 1 ? 'song' : 'songs'}',
                  }, style: c.detail),
                  if (s.items.isEmpty && s.groups.isEmpty)
                    Padding(
                      padding: EdgeInsets.all(c.tokens.emptyInset),
                      child: Text('No matches. Try another spelling.'),
                    ),
                ],
                count: s.groups.length + s.items.length,
                row: (c, index) {
                  if (index < s.groups.length) {
                    final g = s.groups[index];
                    return KeyedSubtree(
                      key: ValueKey(g.recordingId),
                      child: l.parts.searchGroup(c, l, g),
                    );
                  }
                  final item = s.items[index - s.groups.length];
                  if (item.kind == MediaKind.track && item.track != null)
                    return songRow(
                      c,
                      l,
                      item.track!,
                      onTap: () => _openResult(c, l, item),
                    );
                  return ListTile(
                    key: ValueKey((item.kind, item.id)),
                    leading: ClipRRect(
                      borderRadius: BorderRadius.circular(
                        item.kind == MediaKind.artist
                            ? c.tokens.thumbnail
                            : c.tokens.thumbRadius,
                      ),
                      child: SizedBox.square(
                        dimension: c.tokens.thumbnail,
                        child: item.artwork == null
                            ? ColoredBox(
                                color: c.colors.surfaceContainer,
                                child: Icon(
                                  item.kind == MediaKind.artist
                                      ? Icons.person
                                      : Icons.album,
                                ),
                              )
                            : l.art(item.artwork!),
                      ),
                    ),
                    title: Text(item.title),
                    subtitle: Text(
                      [?item.romanizedTitle, item.subtitle].join('\n'),
                    ),
                    trailing:
                        item.kind == MediaKind.playlist &&
                            _playlistActionsEnabled(l)
                        ? _playlistMenu(l, item.id, item.title)
                        : const Icon(Icons.chevron_right),
                    onTap: () => _openResult(c, l, item),
                  );
                },
                footer: [
                  if (s.hasMore)
                    TextButton(
                      onPressed: () => send(
                        c,
                        l.cmd.loadMore(
                          commandId: l.id,
                          target: LoadTarget.search,
                        ),
                      ),
                      child: const Text('Load more'),
                    ),
                ],
              );
            }),
          ),
        ],
      ),
    );
  }
}
