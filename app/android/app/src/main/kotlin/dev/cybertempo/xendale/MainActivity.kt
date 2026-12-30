package dev.cybertempo.xendale

import com.ryanheise.audioservice.AudioServiceActivity
import io.flutter.embedding.engine.FlutterEngine

/**
 * AudioServiceActivity keeps one Flutter engine alive for the media service,
 * so leaving the app (Back, or swiping to another app) doesn't stop playback,
 * and coming back reattaches to the same running app instead of starting a
 * second copy beside the first.
 *
 * Only what needs the window is set up here; the rest is in [XendaleApp].
 */
class MainActivity : AudioServiceActivity() {
    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        UpdateInstaller.register(this, flutterEngine.dartExecutor.binaryMessenger)
    }
}
