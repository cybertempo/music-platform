part of '../ui.dart';

Widget appearancePage(BuildContext c, Luma l) => watch(l.api.uiPrefs, (prefs) {
  final current = ColourProfile.fromPrefs(prefs);
  final t = c.tokens;
  return ListView(
    padding: EdgeInsets.all(t.spaceL),
    children: [
      Row(
        children: [
          action(
            'Back to Settings',
            Icons.arrow_back,
            () => _open(c, Slot.settings),
          ),
          Expanded(child: Text('Appearance', style: c.headline)),
        ],
      ),
      c.gap,
      Text(
        'Colour profile',
        style: TextStyle(fontWeight: FontWeight.w800, fontSize: t.body),
      ),
      SizedBox(height: t.spaceXs),
      Text(
        'Choose an accent for controls, highlights and downloads.',
        style: c.detail,
      ),
      c.gap,
      LayoutBuilder(
        builder: (ctx, box) {
          final minWidth = t.tile - t.spaceXl;
          final gap = t.spaceM;
          final columns =
              ((box.maxWidth + gap) / (c.large ? t.largeTile : minWidth))
                  .floor()
                  .clamp(1, 5);
          final width = (box.maxWidth - gap * (columns - 1)) / columns;
          return Wrap(
            spacing: gap,
            runSpacing: gap,
            children: [
              for (final p in ColourProfile.values)
                SizedBox(
                  width: width,
                  child: _Swatch(
                    profile: p,
                    selected: p == current,
                    onTap: () {
                      if (p != current)
                        send(
                          c,
                          l.cmd.setUiPref(
                            commandId: l.id,
                            key: colourProfileKey,
                            value: p.name,
                          ),
                        );
                    },
                  ),
                ),
            ],
          );
        },
      ),
    ],
  );
});
