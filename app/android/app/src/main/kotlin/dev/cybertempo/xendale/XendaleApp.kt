package dev.cybertempo.xendale

import android.app.Application
import dev.cybertempo.engine_hook.EngineHookPlugin
import io.flutter.embedding.engine.FlutterEngine

/**
 * Sets up what Dart needs from Android, for every Flutter engine. Not in [MainActivity]:
 * the media service can start the app without its window, and songs must be found then too.
 */
class XendaleApp : Application(), EngineHookPlugin.Host {
    override fun onEngineAttached(engine: FlutterEngine) {
        LeftoverPlayers.watch(engine)
        val messenger = engine.dartExecutor.binaryMessenger
        MobileData.attach(this)
        NewPipeChannel.register(messenger)
        PlaybackLocks.register(this, messenger)
        CrashChannel.register(this, messenger)
        OutputChannel.register(this, messenger)
        ConnectionChannel.register(this, messenger)
    }
}
