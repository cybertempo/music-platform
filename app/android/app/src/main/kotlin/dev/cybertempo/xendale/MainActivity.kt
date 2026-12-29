package dev.cybertempo.xendale

import android.content.Intent
import com.ryanheise.audioservice.AudioServiceActivity
import io.flutter.embedding.engine.FlutterEngine

/**
 * AudioServiceActivity keeps one Flutter engine alive for the media service,
 * so leaving the app (Back, or swiping to another app) doesn't stop playback,
 * and coming back reattaches to the same running app instead of starting a
 * second copy beside the first.
 */
class MainActivity : AudioServiceActivity() {
    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        LeftoverPlayers.watch(flutterEngine)
        val messenger = flutterEngine.dartExecutor.binaryMessenger
        NewPipeChannel.register(messenger)
        PlaybackLocks.register(applicationContext, messenger)
        UpdateInstaller.register(this, messenger)
        CrashChannel.register(applicationContext, messenger)
        OutputChannel.register(applicationContext, messenger)
        ConnectionChannel.register(applicationContext, messenger)
        SaveFileChannel.register(this, messenger)
    }

    @Deprecated("Deprecated in Android, but the only way for this kind of activity")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        if (SaveFileChannel.onActivityResult(this, requestCode, resultCode, data)) return
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
    }
}
