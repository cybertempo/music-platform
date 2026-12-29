import 'dart:async';

import 'package:app_api/app_api.dart';

/// A [Read] whose value the adapter sets. Emits only real changes.
class Value<T> implements Read<T> {
  Value(this._current);
  T _current;
  final _changes = StreamController<T>.broadcast();

  @override
  T get current => _current;
  @override
  Stream<T> get changes => _changes.stream;

  /// Whether anything shows it.
  bool get watched => _changes.hasListener;

  void set(T value) {
    if (value == _current) return;
    _current = value;
    _changes.add(value);
  }

  Future<void> close() => _changes.close();
}

/// Artwork the shell can draw: an `https://` or `file://` URL.
final class UrlArt implements ArtworkHandle {
  const UrlArt(this.url);
  final String url;
  @override
  bool operator ==(Object other) => other is UrlArt && other.url == url;
  @override
  int get hashCode => url.hashCode;
}

/// Values by ID, for as many things as the listener opens. Beyond [spare] of them the ones
/// used longest ago are forgotten, unless something still shows them.
class ValueCache<T> {
  ValueCache(this._make, {this.spare = 200, this.onForget});
  final T Function() _make;
  final int spare;

  /// Called with the ID of a forgotten one.
  final void Function(String id)? onForget;
  final _values = <String, Value<T>>{};

  List<String> get ids => _values.keys.toList();
  List<Value<T>> get values => _values.values.toList();

  Value<T> of(String id) {
    // Taken out first, so the newest are last.
    final v = _values.remove(id) ?? Value<T>(_make());
    _values[id] = v;
    if (_values.length > spare) _forget();
    return v;
  }

  void _forget() {
    final old = [
      for (final MapEntry(:key, :value) in _values.entries)
        if (!value.watched) key,
    ];
    // The last one was only just asked for.
    for (final id in old.take(_values.length - spare)) {
      if (id == _values.keys.last) return;
      _values.remove(id);
      onForget?.call(id);
    }
  }
}
