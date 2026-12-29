part of '../ui.dart';

String? _status<T>(AvailabilityResult<T> state, String Function(T) summary) =>
    switch (state) {
      Unsupported<T>() => null,
      Supported<T>(:final value) => summary(value),
    };
Widget _modeStatuses(
  Luma l,
  String? trackId,
  Widget Function(Map<String, String?>) render,
) {
  Widget combine(String? passages) => watch(
    l.api.pulse,
    (pulse) => watch(
      l.api.lift,
      (lift) => watch(
        l.api.cadence,
        (cadence) => watch(
          l.api.intervals,
          (intervals) => render({
            'Mark a passage': passages,
            'Waves': _status(pulse, (v) => _displayLabel(v.mode.name)),
            'Lift': _status(lift, (v) => v.state),
            'Cadence': _status(
              cadence,
              (v) => '${v.mode} · ${v.targetSpm} spm',
            ),
            'Intervals': _status(
              intervals,
              (v) => '${v.schedules.length} schedules',
            ),
          }),
        ),
      ),
    ),
  );
  if (trackId == null) return combine(null);
  return watch(
    l.api.passages(trackId),
    (v) => combine(_status(v, (list) => '${list.length} saved')),
  );
}

Widget futureModes(BuildContext c, Luma l) => watch(
  l.api.playback,
  (p) => _modeStatuses(
    l,
    p.track?.trackId,
    (rows) => ListView(
      padding: _pagePadding(c),
      children: [
        top(c, 'Passages & Waves', back: true),
        c.gap,
        for (final row in rows.entries)
          if (row.value != null ||
              MediaQuery.sizeOf(c).width >= c.tokens.desktop)
            Card(
              child: ListTile(
                contentPadding: EdgeInsets.symmetric(
                  horizontal: c.tokens.spaceL,
                ),
                leading: const Icon(Icons.graphic_eq),
                title: Text(row.key),
                subtitle: Text(
                  row.value ??
                      (p.track == null && row.key == 'Mark a passage'
                          ? 'Choose a recording'
                          : 'Coming later'),
                ),
              ),
            ),
      ],
    ),
  ),
);

Widget _wavesLink(BuildContext c, Luma l, String? id, Widget link) =>
    _modeStatuses(
      l,
      id,
      (states) =>
          MediaQuery.sizeOf(c).width >= c.tokens.desktop ||
              states.values.any((value) => value != null)
          ? link
          : const SizedBox.shrink(),
    );
