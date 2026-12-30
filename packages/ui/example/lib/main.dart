import 'package:material_ui/material_ui.dart';
import 'package:app_api/testing/fake_app_api.dart';
import 'package:ui/ui.dart';

void main() {
  final fake = FakeAppApi();
  final luma = Luma(
    fake,
    (handle) => handle is SampleArt
        ? Image.asset(
            'assets/cover${handle.index}.jpg',
            package: 'ui',
            fit: BoxFit.cover,
          )
        : const Icon(Icons.music_note),
    capabilities: const {
      UiCapability.headphoneTuning,
      UiCapability.loudnessWarning,
      UiCapability.mixRatio,
      UiCapability.createPlaylist,
      UiCapability.queuePoints,
      UiCapability.linkedPlaylists,
      UiCapability.dislikes,
    },
  );
  runApp(
    MaterialApp(
      debugShowCheckedModeBanner: false,
      theme: skin(Brightness.light),
      darkTheme: skin(Brightness.dark),
      themeMode: ThemeMode.dark,
      home: Column(
        children: [
          Material(
            color: const Color(0xff1c1e20),
            child: SafeArea(
              bottom: false,
              child: SizedBox(
                width: double.infinity,
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    vertical: 6,
                    horizontal: 12,
                  ),
                  child: Text(
                    'Xendale demo · Fictional songs · No audio',
                    textAlign: TextAlign.center,
                    style: const TextStyle(
                      fontSize: 13,
                      color: Color(0xffd3f785),
                    ),
                  ),
                ),
              ),
            ),
          ),
          Expanded(child: LumaShell(luma)),
        ],
      ),
    ),
  );
}
