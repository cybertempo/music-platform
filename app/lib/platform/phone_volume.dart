import 'package:flutter/services.dart';

/// One of the volume steps, from 0 to [top], of the [output] music goes to. The phone
/// keeps one for each.
typedef VolumeStep = ({String output, int step, int top});

/// The phone's own music volume, not the app's.
abstract interface class PhoneVolume {
  /// Null if unknown.
  Future<VolumeStep?> read();
  Future<void> set(int step);
}

/// The Android side (OutputChannel.kt).
class SystemPhoneVolume implements PhoneVolume {
  const SystemPhoneVolume();

  static const _channel = MethodChannel('dev.cybertempo.xendale/output');

  @override
  Future<VolumeStep?> read() async =>
      switch (await _channel.invokeMethod<Object?>('volume')) {
        {
          'output': final String output,
          'step': final int step,
          'top': final int top,
        }
            when top > 0 =>
          (output: output, step: step, top: top),
        _ => null,
      };

  @override
  Future<void> set(int step) => _channel.invokeMethod('setVolume', step);
}
