part of '../ui.dart';

Widget searchPage(BuildContext c, Luma l) => Padding(
  padding: EdgeInsets.all(c.tokens.spaceL),
  child: Column(
    children: [
      top(c, 'Search'),
      c.gap,
      TextFormField(
        initialValue: l.api.search.current.query,
        decoration: InputDecoration(
          prefixIcon: Icon(Icons.search),
          hintText: 'Songs, artists or albums',
          border: OutlineInputBorder(
            borderRadius: BorderRadius.all(
              Radius.circular(c.tokens.searchRadius),
            ),
          ),
        ),
        onChanged: (q) => send(
          c,
          l.cmd.search(
            commandId: l.id,
            query: q,
            kind: l.api.search.current.kind,
          ),
        ),
      ),
      c.gap,
      Expanded(
        child: watch(l.api.search, (s) {
          if (s.loading)
            return const Center(
              child: CircularProgressIndicator(semanticsLabel: 'Searching'),
            );
          return ListView(
            children: [
              Wrap(
                children: [
                  for (final k in SearchKind.values)
                    ChoiceChip(
                      label: Text(k.name),
                      selected: k == s.kind,
                      onSelected: (_) => send(
                        c,
                        l.cmd.search(commandId: l.id, query: s.query, kind: k),
                      ),
                    ),
                ],
              ),
              for (final src in s.sources)
                if (!src.browsingUp)
                  Text('${src.source} · ${src.message}', style: c.detail),
              Text(
                s.query.isEmpty
                    ? 'Explore recordings'
                    : '${s.groups.length} recordings',
                style: c.detail,
              ),
              if (s.items.isEmpty && s.groups.isEmpty)
                Padding(
                  padding: EdgeInsets.all(c.tokens.emptyInset),
                  child: Text('No matches. Try another spelling.'),
                ),
              for (final group in s.groups) l.parts.searchGroup(c, l, group),
              for (final item in s.items)
                ListTile(
                  title: Text(item.title),
                  subtitle: Text(
                    [?item.romanizedTitle, item.subtitle].join('\n'),
                  ),
                ),
              if (s.hasMore)
                TextButton(
                  onPressed: () => send(
                    c,
                    l.cmd.loadMore(commandId: l.id, target: LoadTarget.search),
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
