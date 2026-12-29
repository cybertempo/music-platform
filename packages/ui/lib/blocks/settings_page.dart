part of '../ui.dart';

Widget settingsPage(BuildContext c, Luma l) => watch(l.api.appUpdate, (u) {
  final priority =
      u.state == 'available' || u.state == 'ready' || u.state == 'downloading';
  final update = ListTile(
    leading: const Icon(Icons.system_update),
    title: Text('Version ${u.currentVersion} · ${_updateStatus(l)}'),
    trailing: const Icon(Icons.chevron_right),
    onTap: () => _sheet(
      c,
      SingleChildScrollView(
        padding: _pagePadding(c),
        child: l.block(Slot.appUpdates),
      ),
    ),
  );
  Widget heading(String title, {bool first = false}) => Padding(
    padding: EdgeInsets.only(
      top: first ? LumaTokens.headingGap : LumaTokens.sectionGap,
      bottom: LumaTokens.headingGap,
    ),
    child: _sectionHeading(c, title),
  );
  return ListView(
    padding: _pagePadding(c),
    children: [
      top(c, 'Settings', back: MediaQuery.sizeOf(c).width < c.tokens.desktop),
      if (priority) update,
      heading('Appearance', first: !priority),
      watch(
        l.api.uiPrefs,
        (prefs) => ListTile(
          leading: Icon(Icons.palette_outlined, color: c.colors.primary),
          title: const Text('Colour'),
          subtitle: Text(
            customAccent(prefs) == null
                ? ColourProfile.fromPrefs(prefs).label
                : 'Your colour',
          ),
          trailing: const Icon(Icons.chevron_right),
          onTap: () => _open(c, Slot.appearance),
        ),
      ),
      watch(
        l.api.playbackModes,
        (m) =>
            _hasEq(m.effects) ||
                l.supports(UiCapability.headphoneTuning) ||
                l.supports(UiCapability.loudnessWarning)
            ? heading('Sound')
            : const SizedBox.shrink(),
      ),
      _eqLink(
        l,
        ListTile(
          leading: const Icon(Icons.equalizer),
          title: const Text('Equalizer'),
          trailing: const Icon(Icons.chevron_right),
          onTap: () => _open(c, Slot.eq),
        ),
      ),
      if (l.supports(UiCapability.headphoneTuning)) _tuningLink(c, l),
      if (l.supports(UiCapability.loudnessWarning)) l.block(Slot.loudness),

      watch(
        l.api.taste,
        (t) => _withLyrics(
          l,
          (f) =>
              t.status != TasteStatus.unavailable ||
                  f != null ||
                  l.supports(UiCapability.privateMode) ||
                  l.supports(UiCapability.mixRatio)
              ? heading('Playback')
              : const SizedBox.shrink(),
        ),
      ),
      _withLyrics(
        l,
        (feature) => feature == null
            ? const SizedBox.shrink()
            : SwitchListTile(
                secondary: const Icon(Icons.lyrics_outlined),
                title: const Text('Lyrics'),
                subtitle: const Text('Show the words while a song plays'),
                value: feature.on,
                onChanged: (on) => send(
                  c,
                  l.cmd.setFeature(commandId: l.id, id: 'lyrics', on: on),
                ),
              ),
      ),
      watch(
        l.api.taste,
        (t) => t.status == TasteStatus.unavailable
            ? const SizedBox.shrink()
            : ListTile(
                leading: const Icon(Icons.favorite_outline),
                title: const Text('Your music taste'),
                subtitle: const Text('Languages and artists'),
                trailing: const Icon(Icons.chevron_right),
                onTap: () => _open(c, Slot.tasteSetup),
              ),
      ),
      watch(
        l.api.session,
        (s) => Column(
          children: [
            if (l.supports(UiCapability.privateMode))
              SwitchListTile(
                secondary: const Icon(Icons.visibility_off_outlined),
                title: const Text('Private mode'),
                subtitle: Text(s.outsideRequests.join(', ')),
                value: s.privateMode,
                onChanged: (v) =>
                    send(c, l.cmd.setPrivateMode(commandId: l.id, on: v)),
              ),
            if (l.supports(UiCapability.mixRatio))
              ListTile(
                leading: const Icon(Icons.tune),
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

      watch(
        l.api.playback,
        (p) => _wavesLink(
          c,
          l,
          p.track?.trackId,
          ListTile(
            leading: const Icon(Icons.waves),
            title: const Text('Passages & Waves'),
            trailing: const Icon(Icons.chevron_right),
            onTap: () => _open(c, Slot.workout),
          ),
        ),
      ),
      if ([
        UiCapability.offlineExtras,
        UiCapability.wifiOnly,
        UiCapability.downloadQuality,
        UiCapability.storageLimit,
      ].any(l.supports))
        heading('Downloads'),
      if (l.supports(UiCapability.offlineExtras)) ...[
        const Text(
          'What to save with downloads',
          style: TextStyle(fontWeight: FontWeight.w800),
        ),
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
                secondary: const Icon(Icons.wifi),
                title: const Text('Wi-Fi only'),
                value: d.wifiOnly,
                onChanged: (v) =>
                    send(c, l.cmd.setWifiOnly(commandId: l.id, on: v)),
              ),
            if (l.supports(UiCapability.downloadQuality))
              SwitchListTile(
                secondary: const Icon(Icons.data_saver_on),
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
                leading: const Icon(Icons.storage),
                title: const Text('Storage limit'),
                subtitle: Text('${d.storageLimit ~/ 1000000000} GB'),
                trailing: PopupMenuButton<int>(
                  tooltip: 'Storage limit',
                  onSelected: (v) => send(
                    c,
                    l.cmd.setStorageLimit(
                      commandId: l.id,
                      bytes: v * 1000000000,
                    ),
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

      heading('About'),
      if (!priority) update,
      l.block(Slot.crashReports),
      if (l.supports(UiCapability.crashSharing))
        watch(
          l.api.settings,
          (s) => SwitchListTile(
            secondary: const Icon(Icons.bug_report_outlined),
            title: const Text('Share crash reports'),
            value: s.crashReports,
            onChanged: (v) =>
                send(c, l.cmd.setCrashReports(commandId: l.id, on: v)),
          ),
        ),

      ListTile(
        leading: const Icon(Icons.cloud_outlined),
        title: const Text('Source status'),
        trailing: const Icon(Icons.chevron_right),
        onTap: () => _open(c, Slot.sources),
      ),
    ],
  );
});
