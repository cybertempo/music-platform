import 'dart:async';

import 'package:app_api/app_api.dart';
import 'package:flutter/services.dart';

/// Where the system sends the music.
typedef OutputDevice = ({String id, String name, String kind});

abstract interface class OutputEvents {
  Future<OutputDevice?> current();

  /// After a device connects or disconnects.
  Stream<OutputDevice> get changes;
}

/// The Android side (OutputChannel.kt).
class SystemOutputEvents implements OutputEvents {
  SystemOutputEvents() {
    channel.setMethodCallHandler((call) async {
      final d = parse(call.arguments);
      if (call.method == 'changed' && d != null) _changes.add(d);
    });
  }

  static const channel = MethodChannel('dev.cybertempo.music_app/output');
  final _changes = StreamController<OutputDevice>.broadcast();

  @override
  Stream<OutputDevice> get changes => _changes.stream;
  @override
  Future<OutputDevice?> current() async =>
      parse(await channel.invokeMethod<Object?>('current'));

  static OutputDevice? parse(Object? v) => switch (v) {
    {
      'id': final String id,
      'name': final String name,
      'kind': final String kind,
    } =>
      (id: id, name: name, kind: kind),
    _ => null,
  };
}

/// Reports the output at start, after every change, and when playback starts: the
/// listener can also move the music between two connected devices, which the system
/// doesn't announce.
class OutputWatcher {
  OutputWatcher(this._events, Read<Playback> playback, this._report) {
    _subs
      ..add(_events.changes.listen(_set))
      ..add(
        playback.changes.listen((p) {
          final playing = p.status == Status.playing;
          if (playing && !_playing) unawaited(refresh());
          _playing = playing;
        }),
      );
  }

  final OutputEvents _events;
  final void Function(OutputDevice) _report;
  final _subs = <StreamSubscription<Object?>>[];
  bool _playing = false;
  OutputDevice? _last;

  Future<void> refresh() async {
    final OutputDevice? d;
    try {
      d = await _events.current();
    } on PlatformException {
      return; // Keep the last known one.
    }
    if (d != null) _set(d);
  }

  void _set(OutputDevice d) {
    if (d == _last) return;
    _last = d;
    _report(d);
  }

  Future<void> dispose() async {
    for (final s in _subs) {
      await s.cancel();
    }
  }
}
