import 'dart:io';
import 'dart:async';
import 'dart:convert' show latin1;
import 'dart:math';

import 'package:app_api/app_api.dart' show ReportFact;
import 'package:app_api/brand.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:media_kit/media_kit.dart';
import 'package:file_selector/file_selector.dart';
import 'package:flutter/foundation.dart' show defaultTargetPlatform;
import 'package:path_provider/path_provider.dart';
import 'package:permission_handler/permission_handler.dart';

import 'package:ui/ui.dart';

import 'api/engine_app_api.dart';
import 'api/engine_port.dart' show FrbEnginePort;
import 'artwork.dart';
import 'diagnostics/diagnostics.dart';
import 'diagnostics/report.dart' show bytes;
import 'platform/audio_focus.dart';
import 'platform/audio_output.dart';
import 'platform/beep_player.dart';
import 'platform/media_session.dart';
import 'platform/blocked_networks.dart';
import 'platform/connection.dart';
import 'platform/crash_log.dart';
import 'platform/newpipe_resolver.dart';
import 'platform/phone_volume.dart';
import 'platform/system_back.dart';
import 'update/updater.dart';
import 'player/leftover_players.dart';
import 'player/master_volume.dart';
import 'player/media_kit_backend.dart';
import 'player/player_bridge.dart';
import 'src/rust/api/diagnostics.dart' show setConnection;
import 'src/rust/api/dto.dart';
import 'src/rust/api/engine.dart' show engineVersion, startEngine;
import 'src/rust/frb_generated.dart';

/// The folder in Music for saved songs. Not [appName]: renaming the app must not
/// lose the songs already there.
const musicFolderName = 'Xendale';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  // First, so a crash during startup is recorded too. Same folder the engine
  // and the Android host write to.
  final crashes = CrashLog(
    Directory('${(await getApplicationSupportDirectory()).path}/crash'),
  )..install();
  MediaKit.ensureInitialized();
  await RustLib.init();
  startEngine(config: await engineConfig());
  await LeftoverPlayers.closeAll();
  final reporter = Diagnostics(
    const FrbDiagnosticsPort(),
    crashes: crashes,
    share: (copy: copyText, save: saveText),
    facts: () => deviceFacts(crashes),
    appVersion: releaseVersion,
    engineVersion: engineVersion(),
  );
  // YouTube on Android. If it fails to attach, saved and local music still play.
  await NewPipeResolver.attach().catchError((Object e) {
    debugPrint('NewPipe not attached: $e');
    reporter.report('song lookup', 'newpipe_not_attached', e);
  });
  final volume = MasterVolume();
  final backend = LimitedBackend(MediaKitBackend(), volume);
  void Function(bool? online) showConnection = (_) {};
  final connection = ConnectionWatcher((c) {
    setConnection(online: c.online, kind: c.kind, id: c.id);
    showConnection(c.online);
  });
  await PlayerBridge(backend, onError: connection.check).start();
  final api = EngineAppApi(
    const FrbEnginePort(),
    player: backend,
    volume: volume,
    reporter: reporter,
    crashEntries: reporter.crashEntries,
    exportText: exportText,
    beeps: MediaKitBeepPlayer(await getTemporaryDirectory()),
    phoneVolume: Platform.isAndroid ? const SystemPhoneVolume() : null,
    checkVolumeFile: File(
      '${(await getApplicationSupportDirectory()).path}/hearing-check-volume.json',
    ),
    // The engine's own version isn't the release's.
    appVersion: releaseVersion.isEmpty ? 'test build' : releaseVersion,
    osLabel: '${Platform.operatingSystem} ${Platform.operatingSystemVersion}',
    pickFolder: pickFolder,
    blockedNetworks: Platform.isAndroid
        ? BlockedNetworks(const FrbBlockedNetworksPort())
        : null,
    openSetting: Platform.isAndroid ? (_) => openAppSettings() : null,
  )..start();
  // Data saver's "on mobile data". Desktop systems don't say, so there it isn't offered.
  if (Platform.isAndroid) {
    unawaited(api.dataSaverControl.follow(connection));
  }
  showConnection = api.setConnection;
  unawaited(connection.start());
  // Notification, lock screen and background playback (Android). Playback
  // still works in the app if the system refuses the service.
  await MediaSession.start(api.playback, api.commands).catchError((Object e) {
    debugPrint('media session not started: $e');
    reporter.report('notification', 'media_session_not_started', e);
    return null;
  });
  // Pause on unplugged headphones, calls and other players (Android).
  if (Platform.isAndroid) {
    try {
      api.focus = AudioFocus(
        await SystemFocusEvents.open(),
        api.playback,
        api.commands,
        volume,
        listenerPauses: api.listenerPauses.stream,
        onTest: api.onTest,
      );
    } on Object catch (e) {
      debugPrint('audio focus not set up: $e');
      reporter.report('sound output', 'audio_focus_not_set_up', e);
    }
  }
  // Each output has its own headphone tuning. Desktop counts as one output for now.
  if (Platform.isAndroid) {
    final outputs = SystemOutputEvents();
    // First, so it hears of a change before the engine switches to the new output: what
    // was played until then belongs to the old one.
    if (api.has('loudness_warning')) {
      LoudnessWatcher(outputs, api.playback, api.onLoudness);
    }
    unawaited(OutputWatcher(outputs, api.playback, api.setOutput).refresh());
  } else {
    api.setOutput((id: 'device', name: 'This computer', kind: 'speaker'));
  }
  // Release updates from GitHub: checks once at start; installs only on request.
  if (api.has('app_updates')) {
    final updater = Updater(
      host: IoUpdateHost(),
      platform: defaultTargetPlatform,
      cacheDir: await getApplicationCacheDirectory(),
      publish: (u) {
        api.appUpdateValue.set(u);
        if (u.state == 'failed') {
          reporter.report('updates', 'update_failed', u.reason ?? 'unknown');
        }
      },
    );
    api.attachUpdater(updater);
    unawaited(updater.check());
  }
  runApp(MusicApp(api: api));
}

Future<bool> copyText(String text) async {
  await Clipboard.setData(ClipboardData(text: text));
  return true;
}

/// Saves [text] where the listener wants it. False if they cancel.
Future<bool> saveText(String name, String text) async {
  if (Platform.isAndroid) {
    const channel = MethodChannel('dev.cybertempo.xendale/save_file');
    final saved = await channel.invokeMethod<bool>('save', {
      'name': name,
      'text': text,
      'type': name.endsWith('.json') ? 'application/json' : 'text/plain',
    });
    return saved ?? false;
  }
  final to = await getSaveLocation(suggestedName: name);
  if (to == null) return false;
  await File(to.path).writeAsString(text);
  return true;
}

/// The device, for the system information in a report. Not its name, which can be its
/// owner's.
Future<List<ReportFact>> deviceFacts(CrashLog crashes) async {
  final d = await crashes.device();
  return [
    (label: 'Device', value: '${d?['model'] ?? Platform.operatingSystem}'),
    (
      label: 'System',
      value: '${d?['system'] ?? Platform.operatingSystemVersion}',
    ),
    if (d?['processor'] case final String p) (label: 'Processor', value: p),
    if (d?['freeBytes'] case final int free)
      (label: 'Free storage', value: bytes(free)),
  ];
}

/// Gives the listener the crash report: copied on the phone (to paste into a
/// chat), saved through the system dialog on desktop.
Future<bool> exportText(String text) =>
    Platform.isAndroid ? copyText(text) : saveText('crash-report.txt', text);

/// The system folder picker. On Android it first asks to read music (Android
/// 13+: "Music and audio"; older: storage), because the engine reads the files
/// directly; the picker then returns a normal path such as
/// /storage/emulated/0/Music.
Future<String?> pickFolder() async {
  if (Platform.isAndroid && !await musicAccess()) {
    throw const MusicAccessDenied();
  }
  return getDirectoryPath(confirmButtonText: 'Add folder');
}

Future<bool> musicAccess() async {
  if ((await Permission.audio.request()).isGranted) return true;
  // Android 12 and older know only the storage permission.
  return (await Permission.storage.request()).isGranted;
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
      ? '/storage/emulated/0/Music/$musicFolderName'
      : '${(await getDownloadsDirectory())?.parent.path ?? data.path}/Music/$musicFolderName';
  return EngineConfig(
    os: currentOs(),
    deviceId: installId(data),
    deviceName: Platform.localHostname,
    dataDir: data.path,
    cacheDir: cache.path,
    musicRoot: musicRoot,
    // Desktop: the listener's Music folder (the app's own downloads inside it are
    // skipped by the engine). Android needs a media permission first, so for now it
    // lists only the downloads folder, which means no local scan there yet.
    libraryDirs: [
      Platform.isAndroid ? musicRoot : Directory(musicRoot).parent.path,
    ],
  );
}

/// A random ID for this install, made on first start and kept in the app's data
/// folder. It names this device in history (and later sync) without revealing
/// anything about the phone or computer.
String installId(Directory data) {
  final file = File('${data.path}/install_id');
  var keep = true;
  try {
    if (file.existsSync()) {
      final saved = latin1.decode(file.readAsBytesSync()).trim();
      if (RegExp(r'^[0-9a-f]{32}$').hasMatch(saved)) return saved;
    }
  } on FileSystemException {
    keep =
        false; // It is there, and may be readable next time: don't replace it.
  }
  final rnd = Random.secure();
  final id = [
    for (var i = 0; i < 16; i++)
      rnd.nextInt(256).toRadixString(16).padLeft(2, '0'),
  ].join();
  if (keep) {
    // Without storage the app still starts, with an ID for this run only.
    try {
      final part = File('${file.path}.part');
      part.writeAsStringSync(id, flush: true);
      part.renameSync(file.path);
    } on FileSystemException catch (e) {
      debugPrint('install ID not kept: $e');
    }
  }
  return id;
}

/// Screens for features that can be off in this build (`crates/core/src/feature.rs`).
Set<UiCapability> capabilities(bool Function(String feature) has) => {
  if (has('headphone_tuning')) UiCapability.headphoneTuning,
  if (has('loudness_warning')) UiCapability.loudnessWarning,
  if (has('recommendations')) UiCapability.mixRatio,
  if (has('queue_points')) UiCapability.queuePoints,
  if (has('linked_playlists')) UiCapability.linkedPlaylists,
  if (has('dislikes')) UiCapability.dislikes,
  if (has('playlists')) UiCapability.createPlaylist,
};

class MusicApp extends StatefulWidget {
  const MusicApp({super.key, required this.api});
  final EngineAppApi api;

  @override
  State<MusicApp> createState() => _MusicAppState();
}

class _MusicAppState extends State<MusicApp> {
  final back = SystemBack();
  late final AppLifecycleListener _window;
  late final _covers = Covers(() => widget.api.dataSaver.current.active);

  @override
  void initState() {
    super.initState();
    back.attach();
    _window = AppLifecycleListener(onHide: widget.api.onHidden);
  }

  @override
  void dispose() {
    _window.dispose();
    back.detach();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => MaterialApp(
    title: appName,
    debugShowCheckedModeBanner: false,
    theme: skin(Brightness.dark),
    onNavigationNotification: back.onNavigation,
    home: LumaShell(
      Luma(
        widget.api,
        _covers.draw,
        capabilities: capabilities(widget.api.has),
      ),
    ),
  );
}
