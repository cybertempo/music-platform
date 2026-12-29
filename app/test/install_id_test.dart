import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/main.dart';

void main() {
  late Directory dir;
  File file() => File('${dir.path}/install_id');
  setUp(() => dir = Directory.systemTemp.createTempSync('id'));
  tearDown(() => dir.deleteSync(recursive: true));

  test('it is made once and kept', () {
    final id = installId(dir);
    expect(id, matches(r'^[0-9a-f]{32}$'));
    expect(installId(dir), id);
    expect(dir.listSync(), hasLength(1));
  });

  test('a damaged one is replaced', () {
    file().writeAsBytesSync([0xff, 0xfe, 0x00]);
    final id = installId(dir);
    expect(file().readAsStringSync(), id);
  });

  test('the app starts without storage', () {
    final gone = Directory('${dir.path}/gone');
    expect(installId(gone), matches(r'^[0-9a-f]{32}$'));
  });

  test('one that cannot be read now is not replaced', () {
    file().writeAsStringSync('0' * 32);
    IOOverrides.runZoned(
      () => expect(installId(dir), isNot('0' * 32)),
      createFile: (path) => _Locked(path),
    );
    expect(installId(dir), '0' * 32);
  });
}

/// A file that is there but can't be read.
class _Locked implements File {
  _Locked(this.path);
  @override
  final String path;
  @override
  bool existsSync() => true;
  @override
  dynamic noSuchMethod(Invocation i) => throw FileSystemException('no', path);
}
