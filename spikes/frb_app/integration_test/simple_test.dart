import 'package:flutter_test/flutter_test.dart';
import 'package:frb_app/src/rust/api/simple.dart';
import 'package:frb_app/src/rust/frb_generated.dart';
import 'package:integration_test/integration_test.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  setUpAll(() async => await RustLib.init());

  test('sync call into a workspace crate', () {
    expect(greet(name: 'Tom'), 'Hello, Tom! (from spike-core)');
  });

  test('async call on the engine tokio runtime', () async {
    expect(await addLater(a: 40, b: 2), 42);
  });

  test('Rust -> Dart stream', () async {
    final got = await tickStream(n: 5).toList();
    expect(got, [0, 1, 2, 3, 4]);
  });
}
