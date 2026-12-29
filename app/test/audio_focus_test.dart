import 'dart:async';

import 'package:app_api/app_api.dart';
import 'package:app_api/testing/fake_app_api.dart';
import 'package:audio_session/audio_session.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/platform/audio_focus.dart';
import 'package:music_app/player/master_volume.dart';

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
  late MasterVolume volume;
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
      volume = MasterVolume(),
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
  for (final (what, before, during, after) in [
    ('left alone', 100, null, 100),
    ('muted', 100, 0, 0),
    ('turned down', 100, 3, 3),
    ('turned up', 40, 60, 60),
    ('set to what the prompt made of it', 100, 30, 30),
    ('muted from very quiet', 1, 0, 0),
  ]) {
    test('music $what during a prompt is as loud as chosen after it', () async {
      await startPlaying();
      await volume.choose(before);
      events.inter.add(
        AudioInterruptionEvent(true, AudioInterruptionType.duck),
      );
      await settle();
      expect(volume.level, closeTo(before / 100 * AudioFocus.duckShare, 1e-9));
      if (during != null) await volume.choose(during);
      expect(volume.level, lessThanOrEqualTo(volume.chosen / 100));
      events.inter.add(
        AudioInterruptionEvent(false, AudioInterruptionType.duck),
      );
      await settle();
      expect(volume.level, after / 100);
    });
  }
  test('a prompt whose end is never told ends with the next Play', () async {
    await startPlaying();
    events.inter.add(AudioInterruptionEvent(true, AudioInterruptionType.duck));
    await settle();
    await api.commands.pause(commandId: 'x');
    await settle();
    expect(volume.share, AudioFocus.duckShare);
    await api.commands.resume(commandId: 'y');
    await settle();
    expect(volume.share, 1);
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
        MasterVolume(),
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
