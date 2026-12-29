import 'dart:async';

import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/platform/audio_output.dart';

const speaker = (id: 'speaker', name: 'This device', kind: 'speaker');
const buds = (id: 'bluetooth:Buds', name: 'Buds', kind: 'bluetooth');

class FakeOutputs implements OutputEvents {
  final changes$ = StreamController<OutputDevice>.broadcast();
  Completer<OutputDevice?>? pending;
  final volumes = <Completer<double?>>[];
  bool slowVolume = false;
  OutputDevice? now = speaker;
  bool broken = false;
  @override
  Stream<OutputDevice> get changes => changes$.stream;
  double? volume = -12;
  @override
  Future<double?> volumeDb() async => slowVolume
      ? (volumes..add(Completer())).last.future
      : broken
      ? throw PlatformException(code: 'x')
      : volume;
  @override
  Future<OutputDevice?> current() async => pending != null
      ? pending!.future
      : broken
      ? throw PlatformException(code: 'x')
      : now;
}

void main() {
  late FakeAppApi api;
  late FakeOutputs events;
  late List<OutputDevice> seen;
  late OutputWatcher watcher;
  Future<void> settle() =>
      Future<void>.delayed(const Duration(milliseconds: 400));

  setUp(() {
    api = FakeAppApi();
    events = FakeOutputs();
    seen = [];
    watcher = OutputWatcher(events, api.playback, seen.add);
  });

  test('an answer from before the device changed is dropped', () async {
    final gate = events.pending = Completer<OutputDevice?>();
    final old = watcher.refresh();
    events.changes$.add(buds);
    await settle();
    expect(seen.last, buds);
    gate.complete(speaker);
    await old;
    expect(seen.last, buds);
  });
  test('reports the output at start and once per change', () async {
    await watcher.refresh();
    events.changes$.add(buds);
    events.changes$.add(buds);
    await settle();
    expect(seen, [speaker, buds]);
  });

  test('checks again when playback starts', () async {
    await watcher.refresh();
    events.now = buds; // Switched by hand; nothing was announced.
    await api.commands.play(commandId: 'p', trackId: samples.first.trackId);
    await api.commands.resume(commandId: 'r');
    await settle();
    expect(seen, [speaker, buds]);
  });

  test('a failed check keeps the last output', () async {
    await watcher.refresh();
    events.broken = true;
    await watcher.refresh();
    expect(seen, [speaker]);
  });

  test('reports the volume while music plays, and when it stops', () async {
    final heard = <(double, double?)>[];
    final w = LoudnessWatcher(
      events,
      api.playback,
      (secs, db) => heard.add((secs, db)),
      every: const Duration(milliseconds: 50),
    );
    addTearDown(w.dispose);
    await api.commands.setVolume(commandId: 'v', volume: 100);
    await api.commands.play(commandId: 'p', trackId: samples.first.trackId);
    await api.commands.resume(commandId: 'r');
    await settle();
    expect(heard.last.$1, closeTo(0.05, 0.04));
    expect(heard.last.$2, -12.0);
    await api.commands.setVolume(commandId: 'v', volume: 50);
    await settle();
    expect(heard.last.$2, closeTo(-30.1, 0.1));
    events.broken = true;
    await settle();
    final before = heard.length;
    await settle();
    expect(heard, hasLength(before));
    await api.commands.pause(commandId: 's');
    await settle();
    expect(heard.last, (0.0, null));
  });

  test(
    'a late answer about the old output is not used for the new one',
    () async {
      final heard = <(double, double?)>[];
      final w = LoudnessWatcher(
        events,
        api.playback,
        (secs, db) => heard.add((secs, db)),
        every: const Duration(minutes: 1), // Never reached.
      );
      addTearDown(w.dispose);
      events.slowVolume = true;
      await api.commands.setVolume(commandId: 'v', volume: 100);
      await api.commands.play(commandId: 'p', trackId: samples.first.trackId);
      await api.commands.resume(commandId: 'r');
      await settle();
      final old = [...events.volumes];
      events.changes$.add(buds);
      await settle();
      events.volumes.last.complete(-6);
      for (final v in old) {
        v.complete(-40);
      }
      await settle();
      await api.commands.pause(commandId: 's');
      await settle();
      final levels = {for (final (_, db) in heard) ?db};
      expect(levels, {-6.0});
    },
  );

  test('every bit of listening counts, at its own volume', () async {
    final heard = <(double, double?)>[];
    final w = LoudnessWatcher(
      events,
      api.playback,
      (secs, db) => heard.add((secs, db)),
      every: const Duration(minutes: 1), // Never reached.
    );
    addTearDown(w.dispose);
    Future<void> wait(int ms) =>
        Future<void>.delayed(Duration(milliseconds: ms));
    double at(num db) => heard
        .where((h) => h.$2 != null && (h.$2! - db).abs() < 0.2)
        .fold(0, (sum, h) => sum + h.$1);
    await api.commands.setVolume(commandId: 'v', volume: 100);
    await api.commands.play(commandId: 'p', trackId: samples.first.trackId);
    for (var i = 0; i < 4; i++) {
      await api.commands.resume(commandId: 'r$i');
      await wait(110);
      await api.commands.pause(commandId: 's$i');
      await wait(60); // Silence doesn't count.
    }
    expect(at(-12), inInclusiveRange(0.4, 0.62));
    expect(heard.last, (0.0, null));

    // The app's volume goes down, then the sound moves to another device.
    heard.clear();
    await api.commands.resume(commandId: 'r');
    await wait(100);
    await api.commands.setVolume(commandId: 'w', volume: 50);
    await wait(100);
    events.volume = -3;
    events.changes$.add(buds);
    await wait(100);
    await api.commands.pause(commandId: 's');
    await wait(10);
    for (final db in [-12, -30.06, -21.06]) {
      expect(at(db), closeTo(0.1, 0.05), reason: '$db dB in $heard');
    }

    // The system doesn't say how loud it is until later: the time isn't lost.
    heard.clear();
    events.broken = true;
    events.changes$.add(speaker);
    await api.commands.resume(commandId: 'q');
    await wait(50);
    events.changes$.add(speaker);
    await wait(50);
    events.broken = false;
    events.changes$.add(buds);
    await wait(20);
    await api.commands.pause(commandId: 't');
    await wait(10);
    expect(at(-21.06), greaterThan(0.09));
  });

  test('malformed messages are ignored', () {
    expect(SystemOutputEvents.parse({'id': 'a', 'name': 'b', 'kind': 'c'}), (
      id: 'a',
      name: 'b',
      kind: 'c',
    ));
    expect(SystemOutputEvents.parse({'id': 1}), isNull);
    expect(SystemOutputEvents.parse(null), isNull);
  });
}
