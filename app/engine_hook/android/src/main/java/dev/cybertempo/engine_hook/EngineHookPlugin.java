package dev.cybertempo.engine_hook;

import android.content.Context;
import androidx.annotation.NonNull;
import io.flutter.embedding.engine.FlutterEngine;
import io.flutter.embedding.engine.plugins.FlutterPlugin;

/**
 * Calls the app's Application for every Flutter engine, before its Dart code runs.
 *
 * <p>The media service can start an engine without the window: Android does so to offer "resume
 * playing" after it ended the app, and a headset button does too. MainActivity isn't there then,
 * so what it sets up would be missing for as long as the process lives. Flutter hands every engine
 * to its plugins, which is why this is one.
 */
public final class EngineHookPlugin implements FlutterPlugin {
    /** Implemented by the Application. */
    public interface Host {
        void onEngineAttached(@NonNull FlutterEngine engine);
    }

    @Override
    @SuppressWarnings("deprecation") // The only way to the engine from here.
    public void onAttachedToEngine(@NonNull FlutterPluginBinding binding) {
        Context app = binding.getApplicationContext().getApplicationContext();
        if (app instanceof Host) ((Host) app).onEngineAttached(binding.getFlutterEngine());
    }

    @Override
    public void onDetachedFromEngine(@NonNull FlutterPluginBinding binding) {}
}
