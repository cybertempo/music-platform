part of '../ui.dart';

Widget appearancePage(BuildContext c, Luma l) => watch(l.api.uiPrefs, (prefs) {
  final current = ColourProfile.fromPrefs(prefs);
  final custom = customAccent(prefs);
  final t = c.tokens;
  return ListView(
    padding: const EdgeInsets.fromLTRB(20, 0, 20, 20),
    children: [
      SizedBox(
        height: 56,
        child: Row(
          children: [
            Transform.translate(
              offset: const Offset(-10, 0),
              child: action('Back', Icons.arrow_back, () => _back(c)),
            ),
            Expanded(child: Text('Appearance', style: c.headline)),
          ],
        ),
      ),
      const Text(
        'Colour',
        style: TextStyle(fontSize: 18, fontWeight: FontWeight.w800),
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
              SizedBox(
                width: width,
                child: _Swatch(
                  custom: _parseAccent(prefs[customColourKey]),
                  selected: custom != null,
                  onTap: () => _chooseColour(
                    c,
                    l,
                    _parseAccent(prefs[customColourKey]) ?? current.accent,
                  ),
                ),
              ),
              for (final p in ColourProfile.values)
                SizedBox(
                  width: width,
                  child: _Swatch(
                    profile: p,
                    selected: custom == null && p == current,
                    onTap: () {
                      if (custom != null || p != current)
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
