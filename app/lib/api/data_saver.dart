import 'dart:async';

import 'package:app_api/app_api.dart';

import '../platform/connection.dart';
import 'engine_app_api.dart';
import 'engine_port.dart';
import 'value.dart';

/// The `dataSaver` stream, and saving songs only on Wi-Fi. The engine owns the settings
/// and lowers the audio; this shows them and tells the engine about the connection.
class DataSaverControl {
  DataSaverControl(this.api);
  final EngineAppApi api;
  EnginePort get _e => api.port;

  final value = Value<DataSaver>((
    available: false,
    mode: DataSaverMode.off,
    active: false,
    knowsConnection: false,
  ));

  bool _on = false;
  ConnectionEvents? _connection;
  StreamSubscription<bool>? _sub;

  /// Bumped by every report, so a slow first answer can't undo a newer one.
  int _reports = 0;

  void start({required bool on}) {
    _on = on;
    refresh();
  }

  /// Follows the device's connection. Without it, "on mobile data" never applies.
  Future<void> follow(ConnectionEvents connection) async {
    if (!_on) return;
    _connection = connection;
    _sub = connection.changes.listen((mobile) => unawaited(_report(mobile)));
    final before = _reports;
    try {
      final mobile = await connection.onMobileData();
      if (_reports == before) await _report(mobile);
    } on Object catch (e) {
      if (_reports == before) {
        _connection = null;
        api.noticeWarning('Can\'t tell mobile data from Wi-Fi: $e');
      }
    }
    refresh();
  }

  Future<void> _report(bool mobile) async {
    _reports++;
    try {
      await _e.setOnMobileData(mobile);
    } on Object catch (e) {
      api.noticeWarning('Data saver couldn\'t follow the connection: $e');
    }
    refresh();
  }

  void refresh() {
    if (!_on) return;
    final DataSaverDto s;
    try {
      s = _e.dataSaver();
    } on Object {
      return; // Keep showing the last known state.
    }
    value.set((
      available: true,
      mode: switch (s.mode) {
        DataSaverModeDto.off => DataSaverMode.off,
        DataSaverModeDto.mobileData => DataSaverMode.mobileData,
        DataSaverModeDto.always => DataSaverMode.always,
      },
      active: s.active,
      knowsConnection: _connection != null,
    ));
    final d = api.downloadSettingsValue.current;
    api.downloadSettingsValue.set((
      quality: d.quality,
      wifiOnly: s.wifiOnlySaves,
      storageLimit: d.storageLimit,
      extras: d.extras,
      folder: d.folder,
      folderWorks: d.folderWorks,
      moving: d.moving,
    ));
  }

  Future<void> setMode(DataSaverMode mode) async {
    await _e.setDataSaver(switch (mode) {
      DataSaverMode.off => DataSaverModeDto.off,
      DataSaverMode.mobileData => DataSaverModeDto.mobileData,
      DataSaverMode.always => DataSaverModeDto.always,
    });
    refresh();
  }

  Future<void> setWifiOnly(bool on) async {
    await _e.setWifiOnlySaves(on);
    refresh();
  }

  void dispose() => unawaited(_sub?.cancel());
}
