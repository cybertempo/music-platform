import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/foundation.dart' show FlutterError;
import 'package:flutter_test/flutter_test.dart';

Future<void> testExecutable(FutureOr<void> Function() testMain) async {
  final original = goldenFileComparator;
  if (original is LocalFileComparator) {
    goldenFileComparator = _MacGoldenComparator(
      original.basedir.resolve('flutter_test_config.dart'),
    );
  }
  // testMain registers tests. They execute later in this suite's isolate.
  await testMain();
}

class _MacGoldenComparator extends LocalFileComparator {
  _MacGoldenComparator(super.testFile);

  // Flutter reports a fraction. Allow 0.1% for host text rasterization.
  static const _tolerance = 0.001;

  @override
  Future<bool> compare(Uint8List imageBytes, Uri golden) async {
    final result = await GoldenFileComparator.compareLists(
      imageBytes,
      await getGoldenBytes(golden),
    );
    try {
      if (result.passed || result.diffPercent <= _tolerance) return true;
      throw FlutterError(await generateFailureOutput(result, golden, basedir));
    } finally {
      result.dispose();
    }
  }
}
