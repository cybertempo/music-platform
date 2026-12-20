// Headless check of the media_kit path: open a URL, reach audio, apply the
// 10-band lavfi EQ, change one band live with af-command, seek, complete.
// Set SPIKE_URLS to a comma-separated list (http(s) URLs or file paths).
// Run: flutter test integration_test/playback_test.dart -d <linux|macos|android-id>
//        --dart-define=SPIKE_URLS=<url1>,<url2>
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:media_kit/media_kit.dart';
import 'package:player_spike/main.dart';

const urls = String.fromEnvironment('SPIKE_URLS');
const nullAudio = bool.fromEnvironment('SPIKE_NULL_AUDIO'); // CI/containers with no sound card

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  setUpAll(MediaKit.ensureInitialized);

  for (final url in urls.split(',').where((u) => u.isNotEmpty)) {
    testWidgets('plays + EQ: $url', (tester) async {
      await tester.runAsync(() async {
        final player = Player();
        final mpv = player.platform as NativePlayer;
        if (nullAudio) await mpv.setProperty('ao', 'null');
        final errors = <String>[];
        player.stream.error.listen(errors.add);

        await mpv.setProperty('af', eqChain(List.filled(bands.length, 0)));
        final sw = Stopwatch()..start();
        await player.open(Media(url));
        await player.stream.position
            .firstWhere((p) => p > const Duration(milliseconds: 200))
            .timeout(const Duration(seconds: 20));
        // ignore: avoid_print
        print('[spike] first audio after ${sw.elapsedMilliseconds} ms');

        await mpv.command(['af-command', 'eq0', 'g', '6.0']);
        final af = await mpv.getProperty('af');
        expect(af, contains('@eq0'));
        expect(af, contains('@eq9'));

        final dur = player.state.duration;
        expect(dur, greaterThan(Duration.zero));
        await player.seek(dur * 0.8);
        await player.stream.completed
            .firstWhere((c) => c)
            .timeout(const Duration(seconds: 20));
        expect(errors, isEmpty);
        await player.dispose();
      });
    });
  }
}
