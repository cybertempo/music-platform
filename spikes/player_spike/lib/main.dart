// Phase 0 / spike 2: can media_kit play a resolved YouTube stream URL, and does
// a live lavfi equalizer (the EQ plan) work through libmpv's `af` property?
//
// Run:  flutter run -d macos     (or: -d <android-device-id>)
// Paste a stream URL printed by ytm-spike (step 4a/4b), press Play.
import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:media_kit/media_kit.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  MediaKit.ensureInitialized();
  runApp(const MaterialApp(home: SpikePage()));
}

// 10-band graphic EQ at the planned centre frequencies. Each band is its own
// labelled `equalizer` filter so `af-command` can change one gain in place.
const bands = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

String eqChain(List<double> gains) => [
      for (var i = 0; i < bands.length; i++)
        '@eq$i:lavfi=[equalizer=f=${bands[i]}:t=o:w=1:g=${gains[i].toStringAsFixed(1)}]'
    ].join(',');

class SpikePage extends StatefulWidget {
  const SpikePage({super.key});
  @override
  State<SpikePage> createState() => _SpikePageState();
}

class _SpikePageState extends State<SpikePage> {
  final player = Player();
  final url = TextEditingController();
  final gains = List<double>.filled(bands.length, 0);
  final log = <String>[];
  final subs = <StreamSubscription>[];
  Duration pos = Duration.zero, dur = Duration.zero;

  NativePlayer get mpv => player.platform as NativePlayer;

  void note(String s) {
    debugPrint('[spike] $s');
    setState(() => log.insert(0, s));
  }

  @override
  void initState() {
    super.initState();
    subs.addAll([
      player.stream.position.listen((p) => setState(() => pos = p)),
      player.stream.duration.listen((d) {
        setState(() => dur = d);
        if (d > Duration.zero) note('PASS duration ${d.inSeconds}s');
      }),
      player.stream.playing.listen((p) => note('playing=$p')),
      player.stream.error.listen((e) => note('FAIL error: $e')),
      player.stream.completed.listen((c) => c ? note('PASS completed') : null),
    ]);
  }

  Future<void> play() async {
    final u = url.text.trim();
    if (u.isEmpty) return;
    final sw = Stopwatch()..start();
    await mpv.setProperty('af', eqChain(gains));
    await player.open(Media(u));
    await player.stream.position.firstWhere((p) => p > Duration.zero);
    note('PASS first audio after ${sw.elapsedMilliseconds} ms');
  }

  // Live update of one band without rebuilding the chain (tests the glitch-free path).
  Future<void> setBand(int i, double g) async {
    setState(() => gains[i] = g);
    try {
      await mpv.command(['af-command', 'eq$i', 'g', g.toStringAsFixed(1)]);
    } catch (e) {
      note('WARN af-command failed ($e), rebuilding chain');
      await mpv.setProperty('af', eqChain(gains));
    }
  }

  @override
  void dispose() {
    for (final s in subs) {
      s.cancel();
    }
    player.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Scaffold(
        appBar: AppBar(title: const Text('media_kit spike')),
        body: Padding(
          padding: const EdgeInsets.all(12),
          child: Column(children: [
            TextField(controller: url, decoration: const InputDecoration(labelText: 'Stream URL')),
            Row(children: [
              FilledButton(onPressed: play, child: const Text('Play')),
              const SizedBox(width: 8),
              OutlinedButton(onPressed: player.playOrPause, child: const Text('Pause/Resume')),
              const SizedBox(width: 8),
              OutlinedButton(
                onPressed: () => player.seek(dur * 0.9),
                child: const Text('Seek 90%'),
              ),
              const SizedBox(width: 12),
              Text('${pos.inSeconds}s / ${dur.inSeconds}s'),
            ]),
            SizedBox(
              height: 160,
              child: Row(
                mainAxisAlignment: MainAxisAlignment.spaceEvenly,
                children: [
                  for (var i = 0; i < bands.length; i++)
                    Column(children: [
                      Expanded(
                        child: RotatedBox(
                          quarterTurns: 3,
                          child: Slider(
                            min: -12,
                            max: 12,
                            value: gains[i],
                            onChanged: (g) => setBand(i, g),
                          ),
                        ),
                      ),
                      Text(bands[i] >= 1000 ? '${bands[i] ~/ 1000}k' : '${bands[i]}'),
                    ]),
                ],
              ),
            ),
            const Divider(),
            Expanded(child: ListView(children: [for (final l in log) Text(l)])),
          ]),
        ),
      );
}
