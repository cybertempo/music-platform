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
                  Text(_sourceSummary(c, source), style: c.detail),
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

String _sourceSummary(BuildContext c, SourceStatus s) {
  final at = s.retryAfter;
  final playable = [
    if (s.savedPlayable) 'Saved',
    if (s.localPlayable) 'local',
    if (s.navidromePlayable) 'Navidrome',
  ];
  final time = at == null ? null : DateTime.fromMillisecondsSinceEpoch(at);
  final labels = MaterialLocalizations.of(c);
  return [
    s.reason == SourceDownReason.blocked_by_provider
        ? 'Provider blocked this network. Verification required.'
        : s.message,
    if (time != null)
      'Next retry · ${labels.formatMediumDate(time)} ${labels.formatTimeOfDay(TimeOfDay.fromDateTime(time))}',
    if (s.reason != null && playable.isNotEmpty)
      'Still playable · ${playable.join(", ")}',
  ].join('\n');
}
