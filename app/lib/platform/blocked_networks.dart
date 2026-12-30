import 'package:app_api/app_api.dart';
import 'package:flutter/services.dart';

import '../api/value.dart';
import '../src/rust/api/blocked.dart' as rust;

/// The engine's side, so tests can stand in for it.
abstract interface class BlockedNetworksPort {
  Stream<rust.BlockedNetworkDto> events();
  bool mobileData();
  void setMobileData(bool on);
}

class FrbBlockedNetworksPort implements BlockedNetworksPort {
  const FrbBlockedNetworksPort();
  @override
  Stream<rust.BlockedNetworkDto> events() => rust.blockedNetworkEvents();
  @override
  bool mobileData() => rust.mobileDataWhenBlocked();
  @override
  void setMobileData(bool on) => rust.setMobileDataWhenBlocked(on_: on);
}

/// What the screens show and can do about a network that YouTube refuses.
class BlockedNetworks {
  BlockedNetworks(this._port);

  static const channel = MethodChannel('dev.cybertempo.xendale/youtube_link');

  final BlockedNetworksPort _port;
  final state = Value<AvailabilityResult<BlockedNetwork>>(const Unsupported());
  int? _askAgainAt;
  bool _overMobile = false;

  void start() {
    _show();
    _port.events().listen((e) {
      _askAgainAt = e.askAgainAt;
      _overMobile = e.overMobile;
      _show();
    }, onError: (Object _) {});
  }

  void _show() => state.set(
    Supported((
      askAgainAt: _askAgainAt,
      mobileData: _port.mobileData(),
      overMobile: _overMobile,
    )),
  );

  bool get _on => state.current is Supported;

  Future<Reply?> allowMobile(bool on) async {
    if (!_on) return null;
    try {
      _port.setMobileData(on);
    } on Object catch (e) {
      return Rejected(ErrorCode.internal, '$e');
    }
    _show();
    return const Ack();
  }

  Future<Reply?> openInYouTube(String trackId) async {
    if (!_on) return null;
    final [source, ...rest] = trackId.split(':');
    if (!const {'ytmusic', 'youtube'}.contains(source)) {
      return const Rejected(ErrorCode.invalid);
    }
    try {
      final id = {'id': rest.join(':')};
      final opened = await channel.invokeMethod<bool>('open', id);
      return opened == true ? const Ack() : const Rejected(ErrorCode.not_found);
    } on Object catch (e) {
      return Rejected(ErrorCode.internal, '$e');
    }
  }
}
