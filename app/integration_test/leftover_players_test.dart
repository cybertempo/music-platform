import 'dart:ffi';
import 'dart:io';
import 'dart:isolate';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:media_kit/ffi/ffi.dart';
import 'package:media_kit/generated/libmpv/bindings.dart' show MPV;
// ignore: implementation_imports
import 'package:media_kit/src/player/native/core/initializer.dart';
// ignore: implementation_imports
import 'package:media_kit/src/player/native/core/native_library.dart';
import 'package:music_app/src/rust/api/players.dart';
import 'package:music_app/src/rust/frb_generated.dart';

/// The app closed by itself on 28 December 2026: Android had destroyed the Flutter engine
/// but not its player, whose stream then ended. libmpv logs that, and called a Dart
/// function that was gone. Without `closeLeftoverPlayers` this test ends the test process.
void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  setUpAll(RustLib.init);

  test('a player left behind does not close the app', () async {
    final song = _silence(seconds: 60);
    final connections = <Socket>[];
    final server = await ServerSocket.bind(InternetAddress.loopbackIPv4, 0);
    addTearDown(server.close);
    server.listen((s) {
      connections.add(s);
      s.listen((_) {
        s.write(
          'HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\n'
          'Content-Length: ${song.length}\r\n\r\n',
        );
        s.add(Uint8List.sublistView(song, 0, 400000));
      }, onError: (Object _) {});
    });

    final port = ReceivePort();
    final gone = ReceivePort();
    final isolate = await Isolate.spawn(
      _app,
      [port.sendPort, 'http://127.0.0.1:${server.port}/song.wav'],
      onExit: gone.sendPort,
      onError: port.sendPort,
    );
    final handle = await _step('opening the song', port.first);
    expect(handle, isA<int>(), reason: 'the isolate failed: $handle');
    playerOpened(handle: handle as int);
    await _until(() => connections.isNotEmpty);
    await Future<void>.delayed(const Duration(milliseconds: 500));

    isolate.kill(priority: Isolate.immediate);
    await _step('ending the isolate', gone.first);
    await _step('closing the player', closeLeftoverPlayers());
    for (final c in connections) {
      c.destroy();
    }
    // Time for the player to notice, if it were still there.
    await Future<void>.delayed(const Duration(seconds: 2));
    // Nothing left: closes nothing twice.
    await _step('closing nothing', closeLeftoverPlayers());
  });
}

/// A media_kit player with one song, in an isolate of its own.
///
/// This is media_kit's libmpv handle with its Dart callback, which is what the crash was
/// about, and not its `Player`. On Linux a `Player` got stuck now and then for reasons that
/// have nothing to do with this test:
/// - It asks libmpv for the audio devices, and libmpv starts and stops a PipeWire thread for
///   that. PipeWire can lose the stop, and libmpv then waits forever. The app doesn't run on
///   Linux, and no other system has PipeWire.
/// - It waits until a small file is safely on the disk. Right after a build, with gigabytes
///   still to be written, that can take longer than 10 seconds.
Future<void> _app(List<Object> args) async {
  NativeLibrary.ensureInitialized();
  final mpv = MPV(DynamicLibrary.open(NativeLibrary.path));
  final handle = await Initializer(mpv).create(
    (_) async {},
    options: {
      'ao': 'null',
      'vid': 'no',
      'idle': 'yes',
      'pause': 'yes',
      'cache': 'yes',
    },
  );
  using((memory) {
    mpv.mpv_request_log_messages(
      handle,
      'error'.toNativeUtf8(allocator: memory).cast(),
    );
    final command = memory<Pointer<Utf8>>(3);
    command[0] = 'loadfile'.toNativeUtf8(allocator: memory);
    command[1] = (args[1] as String).toNativeUtf8(allocator: memory);
    command[2] = nullptr;
    final result = mpv.mpv_command(handle, command.cast());
    if (result < 0) throw StateError('loadfile failed: $result');
  });
  (args[0] as SendPort).send(handle.address);
}

/// Says which step got stuck, instead of only that the test did.
Future<T> _step<T>(String what, Future<T> done) => done.timeout(
  const Duration(seconds: 10),
  onTimeout: () => fail('$what took more than 10 seconds'),
);

Future<void> _until(bool Function() ready) async {
  for (var i = 0; i < 100 && !ready(); i++) {
    await Future<void>.delayed(const Duration(milliseconds: 50));
  }
  expect(ready(), isTrue);
}

/// A silent 16-bit stereo WAV file.
Uint8List _silence({required int seconds}) {
  const rate = 44100;
  final size = rate * 4 * seconds;
  final b = ByteData(44 + size);
  void text(int at, String s) {
    for (var i = 0; i < 4; i++) {
      b.setUint8(at + i, s.codeUnitAt(i));
    }
  }

  text(0, 'RIFF');
  b.setUint32(4, 36 + size, Endian.little);
  text(8, 'WAVE');
  text(12, 'fmt ');
  b.setUint32(16, 16, Endian.little);
  b.setUint16(20, 1, Endian.little);
  b.setUint16(22, 2, Endian.little);
  b.setUint32(24, rate, Endian.little);
  b.setUint32(28, rate * 4, Endian.little);
  b.setUint16(32, 4, Endian.little);
  b.setUint16(34, 16, Endian.little);
  text(36, 'data');
  b.setUint32(40, size, Endian.little);
  return b.buffer.asUint8List();
}
