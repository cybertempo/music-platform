import 'package:app_api/app_api.dart';

import 'engine_app_api.dart';
import 'engine_port.dart';
import 'value.dart';

/// The `moment` stream: moment mode, for what the listener wants right now. The engine
/// understands the words, finds the songs and owns the state; this shows it.
class MomentMode {
  MomentMode(this.api);
  final EngineAppApi api;
  EnginePort get _e => api.port;

  final value = Value<Moment>(_view(MomentStatus.unavailable));

  bool _on = false;
  List<String> _examples = const [];
  List<String> _preview = const [];
  ErrorCode? _error;

  /// Bumped by every start and stop, so an overtaken start doesn't show its result.
  int _turn = 0;
  bool _starting = false;

  bool get isOn => _playing;
  bool _playing = false;

  void start({required bool on}) {
    if (!on) return;
    try {
      _examples = _e.momentExamples();
      _on = true;
    } on Object catch (e) {
      return api.noticeWarning('Moment mode is unavailable: $e');
    }
    refresh();
  }

  /// Reads the engine's state again: a song the listener plays can be a new pick, and a
  /// moment ends by itself after hours without music.
  void refresh() {
    if (!_on) return;
    final MomentDto? m;
    try {
      m = _e.moment();
    } on Object {
      return; // Keep showing the last known state.
    }
    if (_playing != (m != null)) {
      _playing = m != null;
      _loadDisliked();
    }
    value.set(
      _view(
        _starting
            ? MomentStatus.starting
            : m == null
            ? MomentStatus.off
            : MomentStatus.on,
        text: m?.text,
        understood: m?.understood ?? const [],
        loose: m?.loose ?? false,
        picks: [for (final t in m?.picks ?? const <TrackDto>[]) _track(t)],
        examples: _examples,
        preview: _preview,
        error: _error,
      ),
    );
  }

  TrackView _track(TrackDto t) {
    api.tracks[t.id] = t;
    return api.view(t);
  }

  /// A dislike in a moment is gone after it, also when another one takes its place.
  void _loadDisliked() {
    try {
      api.playlists.loadDisliked();
    } on Object {
      return; // Keep showing the last known ones.
    }
  }

  void preview(String text) {
    _preview = List.unmodifiable(_e.understandMoment(text));
    refresh();
  }

  Future<void> fromWords(String text) =>
      _begin(() => _e.startMomentFromWords(text));

  Future<void> fromSongs(List<String> ids) =>
      _begin(() => _e.startMomentFromSongs(ids));

  Future<void> _begin(Future<void> Function() begin) async {
    final turn = ++_turn;
    _starting = true;
    _error = null;
    refresh();
    try {
      await begin();
      _loadDisliked();
    } on Object catch (e) {
      if (turn == _turn) {
        _error = e is BridgeError ? EngineAppApi.codeOf(e) : ErrorCode.internal;
      }
      rethrow;
    } finally {
      if (turn == _turn) {
        _starting = false;
        refresh();
      }
    }
  }

  void stop() {
    _turn++;
    _starting = false;
    _error = null;
    try {
      _e.stopMoment();
    } finally {
      refresh();
    }
  }

  static Moment _view(
    MomentStatus status, {
    String? text,
    List<String> understood = const [],
    bool loose = false,
    List<TrackView> picks = const [],
    List<String> examples = const [],
    List<String> preview = const [],
    ErrorCode? error,
  }) => (
    status: status,
    text: text,
    understood: understood,
    loose: loose,
    picks: picks,
    examples: examples,
    preview: preview,
    error: error,
  );
}
