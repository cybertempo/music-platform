import 'dart:async';
import 'dart:io';

import 'package:app_api/app_api.dart' hide MediaItem;
import 'package:audio_service/audio_service.dart';
import 'package:flutter/services.dart';

import '../api/value.dart';

/// Keeps the CPU (and Wi-Fi, when used) awake while audio plays with the
/// screen off. The foreground media service keeps the process alive, but on
/// its own does not stop the CPU from sleeping, which makes playback stutter.
abstract interface class PlaybackLocks {
  Future<void> hold(bool on);
}

class AndroidPlaybackLocks implements PlaybackLocks {
  static const _channel = MethodChannel('dev.cybertempo.music_app/locks');
  bool? _held;

  @override
  Future<void> hold(bool on) async {
    if (_held == on) return;
    _held = on;
    try {
      await _channel.invokeMethod<void>(on ? 'acquire' : 'release');
    } on PlatformException {
      _held = null;
    } on MissingPluginException {
      _held = null;
    }
  }
}

/// The system's view of playback: the notification, lock screen, headset
/// buttons, Bluetooth and (later) Android Auto. Mirrors the engine's state
/// and forwards the system's buttons as normal commands.
class MediaSession extends BaseAudioHandler with SeekHandler {
  MediaSession(this._playback, this._commands, {this.locks}) {
    _sub = _playback.changes.listen(_show);
    _show(_playback.current);
  }

  final Read<Playback> _playback;
  final Commands _commands;
  final PlaybackLocks? locks;
  late final StreamSubscription<Playback> _sub;
  var _n = 0;
  String? _shownTrack;

  /// Starts the Android media service. Other platforms keep playing while the
  /// window is hidden, so they don't need it yet.
  static Future<MediaSession?> start(Read<Playback> playback, Commands c) {
    if (!Platform.isAndroid) return Future.value();
    return AudioService.init(
      builder: () => MediaSession(playback, c, locks: AndroidPlaybackLocks()),
      config: const AudioServiceConfig(
        androidNotificationChannelId: 'dev.cybertempo.music_app.playback',
        androidNotificationChannelName: 'Playback',
        androidNotificationIcon: 'drawable/ic_stat_music',
        androidNotificationOngoing: true,
        androidStopForegroundOnPause: true,
      ),
    );
  }

  String get _id => 'media-${_n++}';

  static AudioProcessingState _state(Status s) => switch (s) {
    Status.idle => AudioProcessingState.idle,
    Status.loading => AudioProcessingState.loading,
    Status.buffering => AudioProcessingState.buffering,
    Status.playing || Status.paused => AudioProcessingState.ready,
    Status.ended => AudioProcessingState.completed,
    Status.error => AudioProcessingState.error,
  };

  void _show(Playback p) {
    final t = p.track;
    if (t != null && t.trackId != _shownTrack) {
      _shownTrack = t.trackId;
      final art = t.artwork;
      mediaItem.add(
        MediaItem(
          id: t.trackId,
          title: t.title,
          artist: t.artists.map((a) => a.name).join(', '),
          album: t.album.title.isEmpty ? null : t.album.title,
          duration: t.durationMs > 0
              ? Duration(milliseconds: t.durationMs)
              : null,
          artUri: art is UrlArt ? Uri.tryParse(art.url) : null,
        ),
      );
    } else if (t == null && _shownTrack != null) {
      _shownTrack = null;
      mediaItem.add(null);
    }
    // "Wants to play": keep the service and the locks while loading or
    // buffering too, or Android may freeze the app between songs.
    final playing = switch (p.status) {
      Status.playing || Status.loading || Status.buffering => true,
      _ => false,
    };
    playbackState.add(
      PlaybackState(
        controls: [
          MediaControl.skipToPrevious,
          playing ? MediaControl.pause : MediaControl.play,
          MediaControl.skipToNext,
        ],
        systemActions: const {MediaAction.seek},
        androidCompactActionIndices: const [0, 1, 2],
        processingState: _state(p.status),
        playing: playing,
        updatePosition: Duration(milliseconds: p.positionMs),
        updateTime: DateTime.fromMillisecondsSinceEpoch(p.sampledAt),
        errorMessage: p.errorCode?.name,
      ),
    );
    unawaited(locks?.hold(playing));
  }

  @override
  Future<void> play() => _commands.resume(commandId: _id);
  @override
  Future<void> pause() => _commands.pause(commandId: _id);
  @override
  Future<void> skipToNext() => _commands.next(commandId: _id);
  @override
  Future<void> skipToPrevious() => _commands.previous(commandId: _id);
  @override
  Future<void> seek(Duration position) =>
      _commands.seek(commandId: _id, ms: position.inMilliseconds);
  @override
  Future<void> stop() async {
    await _commands.pause(commandId: _id);
    await super.stop();
  }

  Future<void> dispose() async {
    await _sub.cancel();
    await locks?.hold(false);
  }
}
