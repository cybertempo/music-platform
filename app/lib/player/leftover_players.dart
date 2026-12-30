import 'package:flutter/foundation.dart';
import 'package:media_kit/media_kit.dart';

import '../src/rust/api/players.dart' as rust;

/// Tells the Rust side which native players are open, so they can be closed when
/// Android destroys the Flutter engine but keeps the app's process.
///
/// Not in debug builds: there media_kit closes them itself, on a hot restart.
abstract final class LeftoverPlayers {
  static const _on = !kDebugMode;

  /// Before the first player is made.
  static Future<void> closeAll() async {
    if (_on) await rust.closeLeftoverPlayers();
  }

  static PlayerLease opened(Player player) => PlayerLease(
    register: () async {
      if (!_on) return null;
      final handle = await player.handle;
      rust.playerOpened(handle: handle);
      return handle;
    },
    claim: (handle) => rust.playerClosing(handle: handle),
  );
}

/// A close must wait for this exact player's registration. Even concurrent
/// callers may only claim disposal once.
final class PlayerLease {
  PlayerLease({required Future<int?> Function() register, required this.claim})
    : _registered = register();

  final Future<int?> _registered;
  final bool Function(int) claim;
  bool _closing = false;

  Future<bool> take() async {
    if (_closing) return false;
    _closing = true;
    final handle = await _registered;
    return handle == null || claim(handle);
  }
}
