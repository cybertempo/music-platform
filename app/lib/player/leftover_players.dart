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

  static Future<void> opened(Player player) async {
    if (_on) rust.playerOpened(handle: await player.handle);
  }

  /// Right before [player] is disposed.
  static Future<void> closing(Player player) async {
    if (_on) rust.playerClosing(handle: await player.handle);
  }
}
