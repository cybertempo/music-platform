import 'dart:async';

import 'package:media_kit/media_kit.dart';

import 'leftover_players.dart';
import 'player_backend.dart';

class MediaKitBackend implements PlayerBackend {
  MediaKitBackend() {
    _lease = LeftoverPlayers.opened(_player);
    _subs.addAll([
      _player.stream.position.listen((p) => _events.add(BackendPosition(p))),
      _player.stream.duration.listen((d) {
        if (d > Duration.zero) _events.add(BackendDuration(d));
      }),
      _player.stream.playing.listen((_) => _emitState()),
      _player.stream.buffering.listen((_) => _emitState()),
      _player.stream.completed.listen((_) => _emitState()),
      _player.stream.error.listen((e) => _events.add(BackendError(e, forbidden: _looksForbidden(e), network: _looksNetwork(e), unreadable: _looksUnreadable(e)))),
    ]);
  }

  final _player = Player();
  late final PlayerLease _lease;
  final _events = StreamController<BackendEvent>.broadcast();
  final _subs = <StreamSubscription<Object?>>[];

  NativePlayer get _mpv => _player.platform as NativePlayer;

  /// A stream that couldn't be opened or read. mpv logs the connection's error and then
  /// its own.
  static bool _looksNetwork(String e) => e.startsWith('tcp:') || e.startsWith('Failed to open http');

  static bool _looksForbidden(String e) => e.contains('403') || e.contains('410') || e.contains('Forbidden');

  static bool _looksUnreadable(String e) => e.startsWith('Failed to recognize file format');

  void _emitState() => _events.add(state);

  @override
  BackendStateChanged get state {
    final s = _player.state;
    return BackendStateChanged(playing: s.playing, buffering: s.buffering, completed: s.completed);
  }

  @override
  Stream<BackendEvent> get events => _events.stream;

  @override
  Future<void> open(String url, {Map<String, String> headers = const {}, Duration start = Duration.zero, bool autoplay = true}) =>
      _player.open(Media(url, httpHeaders: headers, start: start), play: autoplay);

  @override
  Future<void> play() => _player.play();

  @override
  Future<void> pause() => _player.pause();

  @override
  Future<void> seek(Duration position) => _player.seek(position);

  @override
  Future<void> stop() => _player.stop();

  @override
  Future<void> setVolume(double volume) => _player.setVolume((volume.clamp(0.0, 1.0)) * 100);

  @override
  Future<void> setFilters(String af) => _mpv.setProperty('af', af);

  @override
  Future<void> filterCommand(String label, String param, String value) =>
      _mpv.command(['af-command', label, param, value]);

  @override
  Future<void> dispose() async {
    for (final s in _subs) {
      await s.cancel();
    }
    if (await _lease.take()) await _player.dispose();
    await _events.close();
  }
}
