/// Writes one value at a time, and only the newest of those that wait: while a write runs,
/// newer values replace each other, and the last one is written after it.
class LatestWrite<T> {
  ({T value})? _next;
  bool _running = false;

  bool get busy => _running;

  /// Writes [value] with [write], then calls [done] with what was written last. When a
  /// write runs already, that one goes on with [value], and this returns at once.
  Future<void> write(
    T value,
    Future<void> Function(T) write, {
    required void Function(T) done,
  }) async {
    _next = (value: value);
    if (_running) return;
    _running = true;
    try {
      while (_next != null) {
        final now = _next!.value;
        _next = null;
        try {
          await write(now);
        } on Object {
          if (_next == null) rethrow;
          continue; // Something newer is wanted anyway.
        }
        if (_next == null) done(now);
      }
    } finally {
      _running = false;
    }
  }
}
