import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:media_kit/media_kit.dart';
import 'package:path_provider/path_provider.dart';

import 'platform/newpipe_resolver.dart';
import 'player/media_kit_backend.dart';
import 'player/player_bridge.dart';
import 'src/rust/api/dto.dart';
import 'src/rust/api/engine.dart';
import 'src/rust/frb_generated.dart';

const appName = 'MusicPlatform';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  MediaKit.ensureInitialized();
  await RustLib.init();
  startEngine(config: await engineConfig());
  // YouTube on Android. If it fails to attach, saved and local music still play.
  await NewPipeResolver.attach().catchError((Object e) {
    debugPrint('NewPipe not attached: $e');
  });
  final bridge = PlayerBridge(MediaKitBackend());
  await bridge.start();
  runApp(const MusicApp());
}

OsDto currentOs() => Platform.isAndroid
    ? OsDto.android
    : Platform.isMacOS
        ? OsDto.macOs
        : Platform.isWindows
            ? OsDto.windows
            : OsDto.linux;

Future<EngineConfig> engineConfig() async {
  final data = await getApplicationSupportDirectory();
  final cache = await getApplicationCacheDirectory();
  // Android: shared Music/<App>; desktop: ~/Music/<App>. Phase 2 makes this a setting.
  final musicRoot = Platform.isAndroid
      ? '/storage/emulated/0/Music/$appName'
      : '${(await getDownloadsDirectory())?.parent.path ?? data.path}/Music/$appName';
  return EngineConfig(
    os: currentOs(),
    deviceId: 'dev-${Platform.localHostname}', // Phase 2: random id persisted in settings
    deviceName: Platform.localHostname,
    dataDir: data.path,
    cacheDir: cache.path,
    musicRoot: musicRoot,
    libraryDirs: [musicRoot],
  );
}

class MusicApp extends StatelessWidget {
  const MusicApp({super.key});

  @override
  Widget build(BuildContext context) => MaterialApp(
        title: appName,
        theme: ThemeData(colorSchemeSeed: Colors.deepPurple, useMaterial3: true),
        darkTheme: ThemeData(colorSchemeSeed: Colors.deepPurple, brightness: Brightness.dark, useMaterial3: true),
        home: const HomePage(),
      );
}

class HomePage extends StatelessWidget {
  const HomePage({super.key});

  @override
  Widget build(BuildContext context) {
    final queue = queueSnapshot();
    return Scaffold(
      appBar: AppBar(title: const Text(appName)),
      body: Center(
        child: Text('Engine ${engineVersion()} running · ${queue.entries.length} tracks queued'),
      ),
    );
  }
}
