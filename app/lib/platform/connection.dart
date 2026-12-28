import 'dart:async';

import 'package:flutter/services.dart';

/// Tells whether the device is on mobile data, or another connection the system counts
/// as limited (a phone's hotspot, say).
abstract interface class ConnectionEvents {
  Future<bool> onMobileData();
  Stream<bool> get changes;
}

/// The Android side (ConnectionChannel.kt).
class SystemConnectionEvents implements ConnectionEvents {
  SystemConnectionEvents() {
    channel.setMethodCallHandler((call) async {
      if (call.method == 'changed' && call.arguments is bool) {
        _changes.add(call.arguments as bool);
      }
    });
  }

  static const channel = MethodChannel('dev.cybertempo.xendale/connection');
  final _changes = StreamController<bool>.broadcast();

  @override
  Stream<bool> get changes => _changes.stream;
  @override
  Future<bool> onMobileData() async =>
      await channel.invokeMethod<bool>('mobile') ?? false;
}
