import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/main.dart';
import 'package:ui/ui.dart';

void main() {
  test('a feature that is off in the build hides its screens', () {
    const ids = {
      'headphone_tuning': {UiCapability.headphoneTuning},
      'loudness_warning': {UiCapability.loudnessWarning},
      'recommendations': {UiCapability.mixRatio},
      'downloads': {UiCapability.offlineExtras, UiCapability.removeDownload},
      'playlists': {UiCapability.createPlaylist},
    };
    // The IDs must be the build's own, or the screens would never show.
    final list = File('../crates/core/src/feature.rs').readAsStringSync();
    for (final MapEntry(key: id, value: screens) in ids.entries) {
      expect(list, contains('"$id"'));
      expect(capabilities((f) => f == id), screens);
    }
    expect(capabilities((_) => false), isEmpty);
  });
}
