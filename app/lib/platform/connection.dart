import 'dart:async';
import 'dart:io';

import 'package:flutter/services.dart';

/// The network the device has. [online] is false only when there certainly is none; null
/// when nobody can tell. [id] tells one Wi-Fi from the next.
typedef DeviceConnection = ({bool? online, String kind, String id});

/// Tells whether the device is on mobile data, or another connection the system counts
/// as limited (a phone's hotspot, say).
abstract interface class ConnectionEvents {
  Future<bool> onMobileData();
  Stream<bool> get changes;
}

/// Tells [report] about the device's network, now and after every change, and data saver
/// whether it is a limited one.
///
/// Android says so itself (ConnectionChannel.kt). On a computer the network cards are
/// read when something failed ([check]), and then again until there is a network.
class ConnectionWatcher implements ConnectionEvents {
  ConnectionWatcher(
    this.report, {
    bool? android,
    Future<List<String>> Function()? cards,
    this.every = const Duration(seconds: 5),
  }) : _android = android ?? Platform.isAndroid,
       _cards = cards ?? _interfaces;

  static const channel = MethodChannel('dev.cybertempo.xendale/connection');

  final void Function(DeviceConnection) report;
  final bool _android;
  final Future<List<String>> Function() _cards;
  final Duration every;
  Timer? _again;
  final _limited = StreamController<bool>.broadcast();
  bool? _last;

  @override
  Stream<bool> get changes => _limited.stream;

  /// Computers don't say.
  @override
  Future<bool> onMobileData() async =>
      switch (await channel.invokeMethod<Object?>('current')) {
        {'online': true, 'limited': final bool limited} => limited,
        _ => false,
      };

  Future<void> start() async {
    if (!_android) return check();
    channel.setMethodCallHandler((call) async {
      if (call.method == 'changed') _tell(call.arguments);
    });
    try {
      _tell(await channel.invokeMethod<Object?>('current'));
    } on Object {
      report((online: null, kind: 'unknown', id: ''));
    }
  }

  void _tell(Object? v) {
    if (v case {'online': final bool online, 'kind': final String kind}) {
      report((online: online, kind: kind, id: '${v['id'] ?? ''}'));
    }
    // Losing the network doesn't say: nothing downloads then anyway.
    if (v case {'online': true, 'limited': final bool limited}
        when limited != _last) {
      _last = limited;
      _limited.add(limited);
    }
  }

  /// Something failed that needs a network.
  Future<void> check() async {
    if (_android) return;
    _again?.cancel();
    final List<String> names;
    try {
      names = await _cards();
    } on Object {
      return report((online: null, kind: 'unknown', id: ''));
    }
    final online = names.isNotEmpty;
    report((online: online, kind: online ? 'network' : 'none', id: ''));
    if (!online) _again = Timer(every, check);
  }

  static Future<List<String>> _interfaces() async => [
    for (final i in await NetworkInterface.list()) i.name,
  ];

  void dispose() {
    _again?.cancel();
    unawaited(_limited.close());
  }
}
