import 'dart:async';

import 'package:app_api/app_api.dart';
import 'package:app_api/testing/fake_app_api.dart';
import 'package:audio_session/audio_session.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/platform/audio_focus.dart';

class FakeEvents implements FocusEvents {
  final noisy = StreamController<void>.broadcast();
  final inter = StreamController<AudioInterruptionEvent>.broadcast();
  final active = <bool>[];
  @override
  Stream<void> get becomingNoisy => noisy.stream;
  @override
  Stream<AudioInterruptionEvent> get interruptions => inter.stream;
  @override
  Future<bool> setActive(bool on) async {
    active.add(on);
    return true;
  }
}

void main() {
  late FakeAppApi api;
  late FakeEvents events;
  late StreamController<void> pauses;
  Future<void> settle() =>
      Future<void>.delayed(const Duration(milliseconds: 400));

  Future<void> startPlaying() async {
    final t = samples.first;
    await api.commands.play(commandId: 'p', trackId: t.trackId);
    await api.commands.resume(commandId: 'r');
    await settle();
    expect(api.playback.current.status, Status.playing);
  }

  setUp(() {
    api = FakeAppApi();
    events = FakeEvents();
    pauses = StreamController<void>.broadcast();
    AudioFocus(
      events,
      api.playback,
      api.commands,
      listenerPauses: pauses.stream,
    );
  });

  test('asks for audio focus when playback starts', () async {
    await startPlaying();
    expect(events.active, [true]);
  });

  for (final action in [
    'unplug',
    'permanent loss',
    'manual pause',
    'overlapping call',
  ]) {
    test('a call ending after $action leaves it paused', () async {
      await startPlaying();
      events.inter.add(
        AudioInterruptionEvent(true, AudioInterruptionType.pause),
      );
      await settle();
      expect(api.playback.current.status, Status.paused);
      switch (action) {
        case 'unplug':
          events.noisy.add(null);
        case 'permanent loss':
          events.inter.add(
            AudioInterruptionEvent(true, AudioInterruptionType.unknown),
          );
        case 'manual pause':
          pauses.add(null); // The player is silent already and says nothing.
        case 'overlapping call':
          events.inter.add(
            AudioInterruptionEvent(true, AudioInterruptionType.pause),
          );
      }
      await settle();
      events.inter.add(
        AudioInterruptionEvent(false, AudioInterruptionType.pause),
      );
      await settle();
      expect(api.playback.current.status, Status.paused);
    });
  }
  test('both of two calls must end before the music goes on', () async {
    await startPlaying();
    for (final begin in [true, true, false]) {
      events.inter.add(
        AudioInterruptionEvent(begin, AudioInterruptionType.pause),
      );
      await settle();
      expect(api.playback.current.status, Status.paused);
    }
    events.inter.add(
      AudioInterruptionEvent(false, AudioInterruptionType.pause),
    );
    await settle();
    expect(api.playback.current.status, Status.playing);
  });
  test('a volume set during a navigation prompt stays', () async {
    await startPlaying();
    events.inter.add(AudioInterruptionEvent(true, AudioInterruptionType.duck));
    await settle();
    await api.commands.setVolume(commandId: 'user', volume: 3);
    await settle();
    expect(api.playback.current.volume, 3);
    events.inter.add(AudioInterruptionEvent(false, AudioInterruptionType.duck));
    await settle();
    expect(api.playback.current.volume, 3);
  });
  test('unplugging headphones pauses', () async {
    await startPlaying();
    events.noisy.add(null);
    await settle();
    expect(api.playback.current.status, Status.paused);
  });

  test('a call pauses, and playback resumes when it ends', () async {
    await startPlaying();
    events.inter.add(AudioInterruptionEvent(true, AudioInterruptionType.pause));
    await settle();
    expect(api.playback.current.status, Status.paused);
    events.inter.add(
      AudioInterruptionEvent(false, AudioInterruptionType.pause),
    );
    await settle();
    expect(api.playback.current.status, Status.playing);
  });

  test(
    'does not resume after a call if a sleep timer ended during it',
    () async {
      var ended = 0;
      final calls = FakeEvents();
      final phone = FakeAppApi();
      AudioFocus(
        calls,
        phone.playback,
        phone.commands,
        sleepTimersEnded: () => ended,
      );
      await phone.commands.play(commandId: 'p', trackId: samples.first.trackId);
      await phone.commands.resume(commandId: 'r');
      await settle();
      calls.inter.add(
        AudioInterruptionEvent(true, AudioInterruptionType.pause),
      );
      await settle();
      ended = 1;
      calls.inter.add(
        AudioInterruptionEvent(false, AudioInterruptionType.pause),
      );
      await settle();
      expect(phone.playback.current.status, Status.paused);
    },
  );

  test('does not resume after a call if it was paused before', () async {
    await startPlaying();
    await api.commands.pause(commandId: 'x');
    await settle();
    events.inter.add(AudioInterruptionEvent(true, AudioInterruptionType.pause));
    events.inter.add(
      AudioInterruptionEvent(false, AudioInterruptionType.pause),
    );
    await settle();
    expect(api.playback.current.status, Status.paused);
  });

  test('a navigation prompt lowers the volume, then restores it', () async {
    await startPlaying();
    final before = api.playback.current.volume;
    events.inter.add(AudioInterruptionEvent(true, AudioInterruptionType.duck));
    await settle();
    expect(
      api.playback.current.volume,
      (before * AudioFocus.duckShare).round(),
    );
    events.inter.add(AudioInterruptionEvent(false, AudioInterruptionType.duck));
    await settle();
    expect(api.playback.current.volume, before);
  });

  test('another player taking over pauses for good', () async {
    await startPlaying();
    events.inter.add(
      AudioInterruptionEvent(true, AudioInterruptionType.unknown),
    );
    events.inter.add(
      AudioInterruptionEvent(false, AudioInterruptionType.unknown),
    );
    await settle();
    expect(api.playback.current.status, Status.paused);
  });
}
