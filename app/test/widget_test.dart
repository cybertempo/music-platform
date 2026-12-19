import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/player/player_backend.dart';

void main() {
  test('backend error carries the forbidden flag', () {
    const e = BackendError('HTTP 403', forbidden: true);
    expect(e.forbidden, isTrue);
  });
}
