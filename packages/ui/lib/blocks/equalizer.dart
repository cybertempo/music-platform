part of '../ui.dart';

bool _hasEq(Map<String, String?> effects) =>
    effects.containsKey('EQ') && effects['EQ'] == null;

Widget _eqLink(Luma l, Widget child) => watch(
  l.api.playbackModes,
  (m) => _hasEq(m.effects) || l.supports(UiCapability.headphoneTuning)
      ? child
      : const SizedBox.shrink(),
);

Widget equalizer(BuildContext c, Luma l) => watch(l.api.playbackModes, (m) {
  if (l.supports(UiCapability.headphoneTuning))
    return ListView(
      padding: EdgeInsets.all(c.tokens.spaceL),
      children: [
        Row(
          children: [
            action('Back', Icons.arrow_back, () => _back(c)),
            Expanded(child: top(c, 'Equalizer')),
          ],
        ),
        c.gap,
        _tuningLink(c, l),
      ],
    );
  if (!_hasEq(m.effects)) {
    return Center(
      child: Text(
        m.effects['EQ'] == null || m.effects['EQ'] == 'unsupported'
            ? 'Equalizer · Coming later'
            : 'Equalizer · ${m.effects["EQ"]}',
      ),
    );
  }
  return _equalizerControls(c, l);
});

Widget _equalizerControls(BuildContext c, Luma l) => watch(
  l.api.eq,
  (e) => ListView(
    padding: EdgeInsets.all(c.tokens.spaceL),
    children: [
      top(
        c,
        'Equalizer',
        trailing: Semantics(
          label: 'Enable equalizer',
          child: Switch(
            value: e.enabled,
            onChanged: (v) => send(c, l.cmd.setEq(commandId: l.id, enabled: v)),
          ),
        ),
      ),
      Text(e.bypass ? 'Bypassed' : e.activeProfile, style: c.detail),
      c.gap,
      Wrap(
        spacing: c.tokens.spaceS,
        runSpacing: c.tokens.spaceXs,
        children: [
          for (final name in e.presetNames)
            ChoiceChip(
              label: Text(name),
              selected: name == e.activeProfile,
              onSelected: (_) =>
                  send(c, l.cmd.selectEqPreset(commandId: l.id, name: name)),
            ),
        ],
      ),
      c.gap,
      DecoratedBox(
        decoration: BoxDecoration(
          color: c.colors.surfaceContainer,
          borderRadius: BorderRadius.circular(c.tokens.radiusL),
        ),
        child: Padding(
          padding: EdgeInsets.symmetric(vertical: c.tokens.spaceL),
          child: LayoutBuilder(
            builder: (ctx, d) {
              final step = (d.maxWidth / 10).clamp(
                ctx.large ? ctx.tokens.largeBand : ctx.tokens.band,
                ctx.tokens.maxBand,
              );
              return SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                child: Row(
                  children: [
                    for (final (i, g) in e.bandGains.indexed)
                      SizedBox(
                        width: step,
                        child: Column(
                          children: [
                            Text(
                              g.toStringAsFixed(1),
                              style: TextStyle(color: c.colors.primary),
                            ),
                            RotatedBox(
                              quarterTurns: 3,
                              child: SizedBox(
                                width: c.tokens.eqSliderLength,
                                child: Semantics(
                                  label: '${_bands[i]} Hz',
                                  child: DraftSlider(
                                    value: g.clamp(-12, 12),
                                    min: -12,
                                    max: 12,
                                    divisions: 48,
                                    format: (v) => '${v.toStringAsFixed(1)} dB',
                                    commit: (v) => l.cmd.setEqBand(
                                      commandId: l.id,
                                      index: i,
                                      gainDb: v,
                                    ),
                                  ),
                                ),
                              ),
                            ),
                            Text(_bands[i], style: c.detail),
                          ],
                        ),
                      ),
                  ],
                ),
              );
            },
          ),
        ),
      ),
      Row(
        children: [
          Expanded(child: Text('Hz · ±12 dB', style: c.detail)),
          TextButton(
            onPressed: () => send(c, l.cmd.saveCustomEq(commandId: l.id)),
            child: const Text('Save curve'),
          ),
        ],
      ),
      Text('Preamp   ${e.preampDb.toStringAsFixed(1)} dB'),
      Semantics(
        label: "Preamp",
        child: DraftSlider(
          format: (v) => "${v.toStringAsFixed(1)} dB",
          value: e.preampDb.clamp(-12, 0),
          min: -12,
          max: 0,
          divisions: 24,
          commit: (v) => l.cmd.setPreamp(commandId: l.id, db: v),
        ),
      ),
      SwitchListTile(
        contentPadding: EdgeInsets.zero,
        title: const Text('Auto headroom'),
        value: e.autoHeadroom,
        onChanged: (v) =>
            send(c, l.cmd.setAutoHeadroom(commandId: l.id, on: v)),
      ),
      SwitchListTile(
        contentPadding: EdgeInsets.zero,
        title: const Text('Bypass for comparison'),
        value: e.bypass,
        onChanged: (v) => send(c, l.cmd.setEqBypass(commandId: l.id, on: v)),
      ),
      watch(
        l.api.outputs,
        (o) => TextButton(
          onPressed: () => send(
            c,
            l.cmd.assignEqToOutput(
              commandId: l.id,
              outputId: o.selected,
              profile: e.activeProfile,
            ),
          ),
          child: Text('Assign ${e.activeProfile} to current output'),
        ),
      ),
    ],
  ),
);
