part of '../ui.dart';

String _dismissedUpdate(String version) => 'updates.dismissed.$version';

String? _unseenVersion(Luma l) {
  final u = l.api.appUpdate.current;
  final v = u.availableVersion;
  return u.state == 'available' &&
          v != null &&
          v.isNotEmpty &&
          l.api.uiPrefs.current[_dismissedUpdate(v)] != v
      ? v
      : null;
}

Widget _settingsIcon(BuildContext c, Luma l, IconData icon) => watch(
  l.api.appUpdate,
  (_) => watch(l.api.uiPrefs, (_) {
    if (_unseenVersion(l) == null) return Icon(icon);
    return Semantics(
      label: 'App update available',
      child: Badge(backgroundColor: c.colors.primary, child: Icon(icon)),
    );
  }),
);

Widget appUpdates(BuildContext c, Luma l) => watch(l.api.appUpdate, (u) {
  final downloading = u.state == 'downloading';
  final available = u.state == 'available';
  final ready = u.state == 'ready';
  final disabled = downloading || u.state == 'unsupported';
  final reason = u.reason?.trim() ?? '';
  final notes = u.notes?.trim() ?? '';
  final status = _updateStatus(l);
  final t = c.tokens;
  return Card(
    margin: EdgeInsets.zero,
    child: Padding(
      padding: EdgeInsets.all(t.spaceL),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Semantics(
            header: true,
            child: Text('App updates', style: c.headline),
          ),
          Wrap(
            alignment: WrapAlignment.spaceBetween,
            crossAxisAlignment: WrapCrossAlignment.center,
            spacing: t.spaceS,
            children: [
              Text('Version ${u.currentVersion}', style: c.detail),
              Wrap(
                spacing: t.spaceS,
                children: [
                  for (final channel in ['stable', 'beta'])
                    ChoiceChip(
                      label: Text(channel == 'stable' ? 'Stable' : 'Beta'),
                      selected: u.channel == channel,
                      onSelected: disabled
                          ? null
                          : (selected) {
                              if (selected)
                                send(
                                  c,
                                  l.cmd.setUpdateChannel(
                                    commandId: l.id,
                                    channel: channel,
                                  ),
                                );
                            },
                    ),
                ],
              ),
            ],
          ),
          SizedBox(height: t.spaceS),
          Semantics(
            liveRegion: true,
            child: Text(
              status,
              style: TextStyle(
                color: u.state == 'failed'
                    ? c.colors.error
                    : c.colors.onSurface,
                fontWeight: FontWeight.w700,
              ),
            ),
          ),
          if (ready && reason.isNotEmpty) Text(reason, style: c.detail),
          if (available && notes.isNotEmpty)
            ExpansionTile(
              key: PageStorageKey('releaseNotes ${u.availableVersion}'),
              tilePadding: EdgeInsets.zero,
              title: const Text('Release notes'),
              expandedAlignment: Alignment.centerLeft,
              children: [Text(notes)],
            ),
          SizedBox(height: t.spaceS),
          Wrap(
            spacing: t.spaceS,
            runSpacing: t.spaceS,
            children: [
              OutlinedButton(
                onPressed: disabled
                    ? null
                    : () => send(c, l.cmd.checkForUpdate(commandId: l.id)),
                child: const Text('Check for updates'),
              ),
              if (available || ready)
                FilledButton(
                  onPressed: () => send(c, l.cmd.openUpdate(commandId: l.id)),
                  child: const Text('Update'),
                ),
            ],
          ),
        ],
      ),
    ),
  );
});

String _updateStatus(Luma l) {
  final u = l.api.appUpdate.current;
  final reason = u.reason?.trim() ?? '';
  return switch (u.state) {
    'up_to_date' => 'Up to date',
    'available' =>
      u.availableVersion == null
          ? 'Update available'
          : 'Version ${u.availableVersion} available',
    'downloading' => 'Downloading…',
    'ready' => 'Ready to install',
    'failed' => reason.isEmpty ? 'Update failed' : reason,
    'unsupported' =>
      reason.isEmpty ? 'Updates are unavailable on this device.' : reason,
    _ => 'Update status unavailable',
  };
}
