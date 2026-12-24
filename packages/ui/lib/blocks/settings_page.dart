part of '../ui.dart';

Widget settingsPage(BuildContext c, Luma l) => ListView(
  padding: EdgeInsets.all(c.tokens.spaceL),
  children: [
    top(c, 'Settings'),
    c.gap,
    l.block(Slot.appUpdates),
    l.block(Slot.crashReports),
    _withLyrics(
      l,
      (feature) => feature == null
          ? const SizedBox.shrink()
          : SwitchListTile(
              title: const Text('Lyrics'),
              subtitle: const Text('Show the words while a song plays'),
              value: feature.on,
              onChanged: (on) => send(
                c,
                l.cmd.setFeature(commandId: l.id, id: 'lyrics', on: on),
              ),
            ),
    ),
    c.gap,
    if (l.supports(UiCapability.offlineExtras)) ...[
      Text('What to save with downloads', style: c.headline),
      Text(
        'Audio can play offline even if an extra is missing.',
        style: c.detail,
      ),
      c.gap,
      _Extras(l),
      const Divider(),
    ],
    watch(
      l.api.downloadSettings,
      (d) => Column(
        children: [
          if (l.supports(UiCapability.wifiOnly))
            SwitchListTile(
              title: const Text('Wi-Fi only'),
              value: d.wifiOnly,
              onChanged: (v) =>
                  send(c, l.cmd.setWifiOnly(commandId: l.id, on: v)),
            ),
          if (l.supports(UiCapability.downloadQuality))
            SwitchListTile(
              title: const Text('Data saver'),
              value: d.quality == Quality.dataSaver,
              onChanged: (v) => send(
                c,
                l.cmd.setDownloadQuality(
                  commandId: l.id,
                  quality: v ? Quality.dataSaver : Quality.best,
                ),
              ),
            ),
          if (l.supports(UiCapability.storageLimit))
            ListTile(
              title: const Text('Storage limit'),
              subtitle: Text('${d.storageLimit ~/ 1000000000} GB'),
              trailing: PopupMenuButton<int>(
                tooltip: 'Storage limit',
                onSelected: (v) => send(
                  c,
                  l.cmd.setStorageLimit(commandId: l.id, bytes: v * 1000000000),
                ),
                itemBuilder: (_) => [
                  for (final gb in [5, 10, 20, 50])
                    PopupMenuItem(value: gb, child: Text('$gb GB')),
                ],
              ),
            ),
        ],
      ),
    ),
    watch(
      l.api.session,
      (s) => Column(
        children: [
          if (l.supports(UiCapability.privateMode))
            SwitchListTile(
              title: const Text('Private mode'),
              subtitle: Text(s.outsideRequests.join(', ')),
              value: s.privateMode,
              onChanged: (v) =>
                  send(c, l.cmd.setPrivateMode(commandId: l.id, on: v)),
            ),
          if (l.supports(UiCapability.mixRatio))
            ListTile(
              title: Text(
                '${s.familiarPercent}% familiar · ${100 - s.familiarPercent}% new',
              ),
              subtitle: Semantics(
                label: "Familiar music ratio",
                child: DraftSlider(
                  releaseOnly: true,
                  integer: true,
                  format: (v) => "${v.round()} percent familiar",
                  value: s.familiarPercent.toDouble(),
                  max: 100,
                  commit: (v) => l.cmd.setMixRatio(
                    commandId: l.id,
                    familiarPercent: v.round(),
                  ),
                ),
              ),
            ),
        ],
      ),
    ),
    if (l.supports(UiCapability.crashSharing))
      watch(
        l.api.settings,
        (s) => SwitchListTile(
          title: const Text('Share crash reports'),
          value: s.crashReports,
          onChanged: (v) =>
              send(c, l.cmd.setCrashReports(commandId: l.id, on: v)),
        ),
      ),
    watch(l.api.uiPrefs, (prefs) {
      final profile = ColourProfile.fromPrefs(prefs);
      return ListTile(
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(c.tokens.radiusM),
        ),
        tileColor: c.colors.surfaceContainer,
        leading: Icon(Icons.palette_outlined, color: c.colors.primary),
        title: const Text('Appearance'),
        subtitle: Text(profile.label),
        trailing: const Icon(Icons.chevron_right),
        onTap: () => _open(c, Slot.appearance),
      );
    }),
    c.gap,
    if (l.supports(UiCapability.headphoneTuning)) _tuningLink(c, l),
    if (l.supports(UiCapability.loudnessWarning)) l.block(Slot.loudness),
    _eqLink(
      l,
      ListTile(
        title: const Text('Equalizer'),
        trailing: const Icon(Icons.chevron_right),
        onTap: () => _open(c, Slot.eq),
      ),
    ),
    for (final dest in [
      (Slot.sources, 'Source status'),
      (Slot.workout, 'Passages & workout'),
    ])
      ListTile(
        title: Text(dest.$2),
        trailing: Icon(Icons.chevron_right),
        onTap: () => _open(c, dest.$1),
      ),
    Text('Scrobbling, backups and stats · Coming later', style: c.detail),
  ],
);
