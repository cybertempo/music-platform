part of '../ui.dart';

String _status<T>(AvailabilityResult<T> state, String Function(T) summary) =>
    switch (state) {
      Unsupported<T>() => 'Coming later',
      Supported<T>(:final value) => summary(value),
    };
Widget _modeStatuses(
  Luma l,
  String? trackId,
  Widget Function(Map<String, String>) render,
) {
  Widget combine(String passages) => watch(
    l.api.pulse,
    (pulse) => watch(
      l.api.lift,
      (lift) => watch(
        l.api.cadence,
        (cadence) => watch(
          l.api.intervals,
          (intervals) => render({
            'Mark a passage': passages,
            'Workout pulse': _status(pulse, (v) => v.mode.name),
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
  if (trackId == null) return combine('Choose a recording');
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
      padding: EdgeInsets.all(c.tokens.emptyInset),
      children: [
        top(c, 'Passages & workout'),
        c.gap,
        for (final row in rows.entries)
          Card(
            child: ListTile(
              leading: const Icon(Icons.graphic_eq),
              title: Text(row.key),
              subtitle: Text(row.value),
            ),
          ),
      ],
    ),
  ),
);
