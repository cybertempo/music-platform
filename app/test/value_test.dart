import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/api/latest_write.dart';
import 'package:music_app/api/value.dart';

void main() {
  test('the ones used longest ago are forgotten, watched ones are not', () {
    final gone = <String>[];
    final c = ValueCache<int>(() => 0, spare: 3, onForget: gone.add);
    final watching = c.of('watched').changes.listen((_) {});
    addTearDown(watching.cancel);
    c.of('a').set(1);
    c.of('b').set(2);
    c.of('a'); // Used again.
    c.of('c');
    expect(gone, ['b']);
    expect(c.of('a').current, 1);
    expect(c.ids, ['watched', 'c', 'a']);
  });

  test('a failed write goes on with the newer value, or says so', () async {
    final w = LatestWrite<int>();
    final written = <int>[];
    final done = <int>[];
    Future<void> write(int v) async {
      await Future<void>.delayed(Duration.zero);
      if (v < 0) throw StateError('$v');
      written.add(v);
    }

    final first = w.write(-1, write, done: done.add);
    await w.write(1, write, done: done.add);
    await w.write(2, write, done: done.add);
    await first;
    expect(written, [2]);
    expect(done, [2]);
    await expectLater(w.write(-2, write, done: done.add), throwsStateError);
    expect(w.busy, isFalse);
    await w.write(3, write, done: done.add);
    expect(done, [2, 3]);
  });
}
