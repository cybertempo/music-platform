part of '../ui.dart';

Widget _withWarning(Luma l, Widget child) {
  if (!l.supports(UiCapability.loudnessWarning)) return child;
  return Column(
    children: [
      watch(l.api.loudness, (v) {
        final warning = v.warning;
        if (warning == null) return const SizedBox.shrink();
        return Builder(
          builder: (c) => Material(
            color: c.colors.surfaceContainer,
            child: ConstrainedBox(
              constraints: BoxConstraints(
                maxHeight: MediaQuery.sizeOf(c).height * .25,
              ),
              child: Row(
                children: [
                  Expanded(
                    child: SingleChildScrollView(
                      padding: EdgeInsets.all(c.tokens.spaceL),
                      child: Semantics(
                        liveRegion: true,
                        child: Text(
                          warning == LoudnessWarning.tooLoud
                              ? 'This may be too loud for long listening. Turning it down protects your hearing.'
                              : "You've had about a week's worth of loud listening. Quieter music for a few days helps your ears rest.",
                        ),
                      ),
                    ),
                  ),
                  action(
                    'Dismiss volume warning',
                    Icons.close,
                    () =>
                        send(c, l.cmd.dismissLoudnessWarning(commandId: l.id)),
                  ),
                ],
              ),
            ),
          ),
        );
      }),
      Expanded(child: child),
    ],
  );
}

Widget loudnessSettings(BuildContext c, Luma l) {
  if (!l.supports(UiCapability.loudnessWarning)) return const SizedBox.shrink();
  return watch(l.api.loudness, (v) {
    final limit = v.limitDb.clamp(75.0, 100.0);
    final percent = (v.weekShare * 100).round();
    return Card(
      child: Padding(
        padding: EdgeInsets.all(c.tokens.spaceL),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              secondary: const Icon(Icons.volume_up_outlined),
              title: const Text('Loud-volume warning'),
              subtitle: !v.on
                  ? null
                  : Text(
                      v.levelDb == null
                          ? 'Listening level unavailable'
                          : 'About ${v.levelDb!.round()} dB (estimate)',
                    ),
              value: v.on,
              onChanged: (on) => send(
                c,
                l.cmd.setLoudnessWarnings(
                  commandId: l.id,
                  on: on,
                  limitDb: limit,
                ),
              ),
            ),
            if (v.on) ...[
              Text('Warning limit · ${limit.round()} dB'),
              Semantics(
                label: 'Warning limit',
                child: DraftSlider(
                  value: limit,
                  min: 75,
                  max: 100,
                  divisions: 25,
                  integer: true,
                  releaseOnly: true,
                  format: (value) => '${value.round()} dB',
                  commit: (value) => l.cmd.setLoudnessWarnings(
                    commandId: l.id,
                    on: v.on,
                    limitDb: value,
                  ),
                ),
              ),
              Text(
                'Weekly listening exposure · $percent% (estimate)',
                style: c.detail,
              ),
              SizedBox(height: c.tokens.spaceS),
              LinearProgressIndicator(
                value: v.weekShare.clamp(0.0, 1.0),
                color: c.colors.onSurfaceVariant,
                semanticsLabel: 'Estimated weekly exposure',
                semanticsValue: '$percent%',
              ),
            ],
          ],
        ),
      ),
    );
  });
}
