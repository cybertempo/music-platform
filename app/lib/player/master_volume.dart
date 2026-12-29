import 'player_backend.dart';

/// What makes the music quieter for a while, by itself.
enum Quieter { prompt, hearingCheck, fade }

/// The volume the listener chose, which is the most the music may have.
///
/// Whatever happens by itself (a navigation prompt, a fade) only sets a share of it that
/// is heard, see [setShare]. So nothing has an old volume to put back, and nothing automatic can be
/// louder than the listener's last choice.
///
/// The hearing check's beeps don't follow it: they need a level that only the phone's
/// volume changes, and have their own limit in the engine.
class MasterVolume {
  int _chosen = 100;
  final _shares = <Quieter, double>{};
  final _sounds = <Future<void> Function()>[];

  /// What the listener chose, 0–100.
  int get chosen => _chosen;

  /// How much of it is heard, 0.0–1.0.
  double get share => _shares.values.fold(1, (all, s) => all * s);

  /// What a player is set to, 0.0–1.0.
  double get level => _chosen / 100 * share;

  /// Only for the listener's own choice, and for restoring it at start.
  Future<void> choose(int volume) {
    _chosen = volume.clamp(0, 100);
    return _apply();
  }

  /// Plays the music at this [share] of the chosen volume, 0.0–1.0, because of [why].
  /// Several at once multiply.
  Future<void> setShare(Quieter why, double share) {
    // Not a number means something went wrong: quiet is the safe side.
    _shares[why] = share.isNaN ? 0 : share.clamp(0.0, 1.0);
    return _apply();
  }

  /// Calls [sound] when [level] changes. Before it plays anything, a sound has to set
  /// its level by itself.
  void add(Future<void> Function() sound) => _sounds.add(sound);
  void remove(Future<void> Function() sound) => _sounds.remove(sound);

  Future<void> _apply() => Future.wait([for (final s in _sounds) s()]);
}

/// Sets one player to the [MasterVolume]: one write at a time, always the newest level.
class VolumeSetter {
  VolumeSetter(this._master, this._write);

  final MasterVolume _master;
  final Future<void> Function(double level) _write;
  Future<void> _last = Future.value();

  /// This player's own share of the volume, 0.0–1.0.
  double _own = 1;

  /// What the player has. Null if that isn't known.
  double? _has;

  set own(double v) => _own = v.isNaN ? 0 : v.clamp(0.0, 1.0);

  /// Completes once the player has the level that is right now, and fails if it can't be
  /// set.
  Future<void> call() {
    final mine = _last.then((_) async {
      final level = _master.level * _own;
      if (level == _has) return;
      _has = null;
      await _write(level);
      _has = level;
    });
    _last = mine.catchError((_) {});
    return mine;
  }
}

/// The music player, never louder than the [MasterVolume]. It doesn't start before its
/// volume is set.
class LimitedBackend implements PlayerBackend {
  LimitedBackend(this._player, this._master) {
    _master.add(_setVolume.call);
  }

  final PlayerBackend _player;
  final MasterVolume _master;
  late final _setVolume = VolumeSetter(_master, _player.setVolume);

  /// What was asked for last has been started.
  Future<void> _started = Future.value();

  /// Starts [f] after everything asked for before it, so a Pause can't overtake a Play
  /// that waits for its volume.
  Future<void> _inOrder(Future<void> Function() f, {bool sounds = false}) {
    late final Future<void> running;
    final started = _started.then((_) async {
      if (sounds) await _setVolume();
      running = f()..ignore(); // Its error is passed on below.
    });
    _started = started.catchError((_) {});
    return started.then((_) => running);
  }

  /// The engine's volume: a share of the listener's.
  @override
  Future<void> setVolume(double volume) {
    _setVolume.own = volume;
    return _setVolume();
  }

  @override
  Future<void> open(
    String url, {
    Map<String, String> headers = const {},
    Duration start = Duration.zero,
    bool autoplay = true,
  }) => _inOrder(
    () => _player.open(url, headers: headers, start: start, autoplay: autoplay),
    sounds: true,
  );

  @override
  Future<void> play() => _inOrder(_player.play, sounds: true);

  @override
  Future<void> dispose() {
    _master.remove(_setVolume.call);
    return _player.dispose();
  }

  @override
  Stream<BackendEvent> get events => _player.events;
  @override
  BackendStateChanged get state => _player.state;
  @override
  Future<void> pause() => _inOrder(_player.pause);
  @override
  Future<void> seek(Duration position) =>
      _inOrder(() => _player.seek(position));
  @override
  Future<void> stop() => _inOrder(_player.stop);
  @override
  Future<void> setFilters(String af) => _player.setFilters(af);
  @override
  Future<void> filterCommand(String label, String param, String value) =>
      _player.filterCommand(label, param, value);
}
