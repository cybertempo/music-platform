/// The only seam between the app and the audio engine. Everything else talks to
/// [PlayerBackend], so media_kit (or a fork of it) can be swapped without
/// touching the rest of the app.
library;

import 'dart:async';

/// What the backend reports back. Mirrors `PlayerEventDto` on the Rust side,
/// but stays independent of the generated bridge code.
sealed class BackendEvent {
  const BackendEvent();
}

class BackendStateChanged extends BackendEvent {
  const BackendStateChanged({required this.playing, required this.buffering, required this.completed});
  final bool playing;
  final bool buffering;
  final bool completed;
}

class BackendPosition extends BackendEvent {
  const BackendPosition(this.position);
  final Duration position;
}

class BackendDuration extends BackendEvent {
  const BackendDuration(this.duration);
  final Duration duration;
}

class BackendError extends BackendEvent {
  const BackendError(this.message, {this.forbidden = false, this.network = false});
  final String message;

  /// HTTP 403/410: the stream URL expired or was rejected.
  final bool forbidden;

  /// The stream couldn't be reached.
  final bool network;
}

abstract interface class PlayerBackend {
  Stream<BackendEvent> get events;

  /// What [events] would say about playing and buffering now.
  BackendStateChanged get state;

  /// Completes when what it played before is gone: events after that are about [url].
  Future<void> open(String url, {Map<String, String> headers, Duration start, bool autoplay});
  Future<void> play();
  Future<void> pause();
  Future<void> seek(Duration position);
  Future<void> stop();

  /// 0.0–1.0
  Future<void> setVolume(double volume);

  /// 0.0–1.0, on top of the listener's volume: the sleep timer's fade.
  Future<void> setFade(double level);

  /// Full libmpv `af` chain.
  Future<void> setFilters(String af);

  /// Live change to one labelled filter (`af-command`).
  Future<void> filterCommand(String label, String param, String value);

  Future<void> dispose();
}
