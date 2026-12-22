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
