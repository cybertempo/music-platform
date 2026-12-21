part of '../ui.dart';

Widget sourcesPage(BuildContext c, Luma l) => watch(
  l.api.connectivity,
  (connection) => watch(
    l.api.sources,
    (sources) => ListView(
      padding: EdgeInsets.all(c.tokens.pageInset),
      children: [
        top(c, 'Sources'),
        c.gap,
        Text(connection.state.name.toUpperCase(), style: c.detail),
        for (final source in sources)
          Card(
            child: Padding(
              padding: EdgeInsets.all(c.tokens.spaceL),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(source.source, style: c.headline),
                  Text(source.message, style: c.detail),
                  c.gap,
                  for (final item in [
                    ('Browsing', source.browsingUp),
                    ('Audio', source.audioUp),
                  ])
                    ListTile(
                      contentPadding: EdgeInsets.zero,
                      leading: Icon(
                        item.$2
                            ? Icons.check_circle_outline
                            : Icons.error_outline,
                        color: item.$2 ? c.colors.primary : c.colors.error,
                      ),
                      title: Text(item.$1),
                      subtitle: Text(item.$2 ? 'Available' : 'Down'),
                    ),
                ],
              ),
            ),
          ),
        Text('Server profiles · Coming later', style: c.detail),
      ],
    ),
  ),
);
