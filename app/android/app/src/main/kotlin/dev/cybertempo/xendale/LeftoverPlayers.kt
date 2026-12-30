package dev.cybertempo.xendale

import android.os.Handler
import android.os.Looper
import android.util.Log
import io.flutter.embedding.engine.FlutterEngine

/**
 * Closes the music players when the Flutter engine goes.
 *
 * Once the window and the media service are gone (swiped away while paused), audio_service
 * destroys the engine, but the process lives on. A player left open would then call a Dart
 * function that no longer exists, which closes the app. See app/rust/src/players.rs.
 */
object LeftoverPlayers : FlutterEngine.EngineLifecycleListener {
    private const val TAG = "LeftoverPlayers"

    private external fun silence()
    private external fun close()

    /** Safe to call again for the same engine: it keeps a set of listeners. */
    fun watch(engine: FlutterEngine) = engine.addEngineLifecycleListener(this)

    override fun onPreEngineRestart() {}

    override fun onEngineWillDestroy() {
        try {
            System.loadLibrary("rust_lib_music_app")
            silence()
        } catch (e: UnsatisfiedLinkError) {
            Log.e(TAG, "players not closed", e)
            return
        }
        // Take the batch on the main loop after destroy() returns. Rust runs
        // the blocking teardown on a worker that only owns that batch.
        Handler(Looper.getMainLooper()).post { close() }
    }
}
