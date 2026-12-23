import 'dart:async';

import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/platform/audio_output.dart';

const speaker = (id: 'speaker', name: 'This device', kind: 'speaker');
const buds = (id: 'bluetooth:Buds', name: 'Buds', kind: 'bluetooth');

class FakeOutputs implements OutputEvents {
  final changes$ = StreamController<OutputDevice>.broadcast();
  OutputDevice? now = speaker;
  bool broken = false;
  @override
  Stream<OutputDevice> get changes => changes$.stream;
  double? volume = -12;
  @override
  Future<double?> volumeDb() async =>
      broken ? throw PlatformException(code: 'x') : volume;
  @override
  Future<OutputDevice?> current() async =>
      broken ? throw PlatformException(code: 'x') : now;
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
    expect(heard.last, (0.05, -12.0));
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
