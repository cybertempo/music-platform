import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/player/leftover_players.dart';

void main() {
  test('stop waits for registration and claims the same handle once', () async {
    final registered = Completer<int?>();
    final claims = <int>[];
    final lease = PlayerLease(
      register: () => registered.future,
      claim: (id) {
        claims.add(id);
        return true;
      },
    );
    final first = lease.take();
    expect(await lease.take(), isFalse);
    expect(claims, isEmpty);
    registered.complete(12);
    expect(await first, isTrue);
    expect(claims, [12]);
  });

  test('native teardown already owns this player', () async {
    final lease = PlayerLease(register: () async => 3, claim: (_) => false);
    expect(await lease.take(), isFalse);
  });
}
