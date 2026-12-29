import 'dart:async';
import 'dart:io';

import '../src/rust/api/dto.dart';
import '../src/rust/api/engine.dart';
import 'player_backend.dart';

/// Connects the Rust engine to a [PlayerBackend]: runs [PlayerCommandDto]s and
/// reports backend events back as [PlayerEventDto]s, tagged with the entry id
/// that is currently loaded. While one entry replaces another, the backend may still
/// speak of the old one, so nothing is reported until the new one is open.
class PlayerBridge {
  PlayerBridge(this.backend);

  final PlayerBackend backend;
  BigInt? _entry;

  /// The engine's number for the Load that [_entry] came with; 0 while nothing is
  /// loaded. The same entry can be loaded again, and reports can arrive late.
  int _number = 0;

  /// Counts the reports, for the engine to tell which is newer.
  int _reports = 0;

  /// Goes up with every Load and Stop, so an open that finishes late knows it.
  int _load = 0;
  bool _opening = false;

  /// The entry an Ended was already reported for. media_kit reports "completed"
  /// more than once per track end; a second Ended would replay repeat-one twice
  /// or risk a double skip.
  BigInt? _endedFor;
  Duration? _lastReported;
  final _subs = <StreamSubscription<Object?>>[];

  Future<void> start() async {
    _subs.add(playerCommands().listen(_run));
    _subs.add(backend.events.listen(_report));
  }

  Future<void> _run(PlayerCommandDto c) async {
    switch (c) {
      case PlayerCommandDto_Load(
        load: final number,
        :final entryId,
        :final source,
        :final startMs,
        :final autoplay,
      ):
        final load = ++_load;
        _opening = true;
        Object? failed;
        try {
          await backend.open(
            source.url,
            headers: {for (final (k, v) in source.headers) k: v},
            start: Duration(milliseconds: startMs.toInt()),
            autoplay: autoplay,
          );
        } on Object catch (e) {
          failed = e;
        }
        if (load != _load) return; // Something newer was asked for meanwhile.
        _opening = false;
        _entry = entryId;
        _number = number;
        _endedFor = null;
        _lastReported = null;
        await _report(failed == null ? backend.state : BackendError('$failed'));
      case PlayerCommandDto_Preload():
        break; // Phase 2: gapless via media_kit playlist append.
      case PlayerCommandDto_ClearPreload():
        break;
      case PlayerCommandDto_Play():
        await backend.play();
      case PlayerCommandDto_Pause():
        await backend.pause();
      case PlayerCommandDto_Seek(:final positionMs):
        await backend.seek(Duration(milliseconds: positionMs.toInt()));
      case PlayerCommandDto_Stop():
        _load++;
        _opening = false;
        _entry = null;
        _number = 0;
        await backend.stop();
      case PlayerCommandDto_SetVolume(:final volume):
        await backend.setVolume(volume);
      case PlayerCommandDto_SetFilters(:final af):
        await backend.setFilters(af);
      case PlayerCommandDto_FilterCommand(
        :final label,
        :final param,
        :final value,
      ):
        await backend.filterCommand(label, param, value);
    }
  }

  Future<void> _report(BackendEvent e) async {
    if (_opening) return;
    // Taken now: by the time the report is ready, another load may have begun.
    final entry = _entry, load = _number, seq = ++_reports;
    Future<void> send(PlayerEventDto e) =>
        reportPlayerEvent(load: load, seq: seq, event: e);
    if (e is BackendStateChanged && e.completed) {
      if (entry == null || _endedFor == entry) return;
      _endedFor = entry;
      await send(PlayerEventDto.ended(entryId: entry));
      return;
    }
    final PlayerEventDto? dto = switch (e) {
      BackendStateChanged(:final playing, :final buffering) =>
        PlayerEventDto.state(
          entryId: entry,
          state: buffering
              ? PlaybackStateDto.buffering
              : playing
              ? PlaybackStateDto.playing
              : PlaybackStateDto.paused,
        ),
      // Throttle position reports to ~1/s; the UI reads position from the backend directly.
      BackendPosition(:final position)
          when entry != null && _isNews(position) =>
        () {
          _lastReported = position;
          return PlayerEventDto.position(
            entryId: entry,
            positionMs: BigInt.from(position.inMilliseconds),
            sampledAtUnixMs: BigInt.from(DateTime.now().millisecondsSinceEpoch),
          );
        }(),
      BackendDuration(:final duration) when entry != null =>
        PlayerEventDto.duration(
          entryId: entry,
          durationMs: BigInt.from(duration.inMilliseconds),
        ),
      BackendError(:final message, :final forbidden, :final network) =>
        PlayerEventDto.error(
          entryId: entry,
          kind: forbidden
              ? PlayerErrorKindDto.forbidden
              : network
              ? PlayerErrorKindDto.network
              : PlayerErrorKindDto.other,
          message: '$message [${await _connection()}]',
        ),
      _ => null,
    };
    if (dto != null) await send(dto);
  }

  /// The kind of connection the phone or computer has now, by the names its network
  /// cards go by (no permission needed). For the crash report.
  static Future<String> _connection() async {
    try {
      final names = [for (final i in await NetworkInterface.list()) i.name];
      return connectionKind(names);
    } on Object {
      return 'connection unknown';
    }
  }

  bool _isNews(Duration position) {
    final last = _lastReported;
    return last == null ||
        (position - last).abs() >= const Duration(seconds: 1);
  }

  Future<void> dispose() async {
    // FRB stream cancels only complete once Rust drops the sink, so don't await them.
    for (final s in _subs) {
      unawaited(s.cancel());
    }
    await backend.dispose();
  }
}

/// `[wlan0, tun0]` → `Wi-Fi + VPN`
String connectionKind(List<String> interfaces) {
  final kinds = {
    for (final n in interfaces)
      if (n.startsWith('wlan'))
        'Wi-Fi'
      else if (n.startsWith('rmnet') || n.startsWith('ccmni'))
        'mobile data'
      else if (n.startsWith('tun') || n.startsWith('wg') || n.startsWith('ppp'))
        'VPN'
      else if (n != 'lo' && !n.startsWith('dummy'))
        'other',
  };
  return kinds.isEmpty ? 'no connection' : kinds.join(' + ');
}
