package dev.cybertempo.music_app

import android.content.Context
import android.net.wifi.WifiManager
import android.os.Build
import android.os.PowerManager
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel

/**
 * Keeps the CPU and Wi-Fi awake while music plays with the screen off.
 * Held only while playing (or loading the next song) and released on pause,
 * so it doesn't drain the battery when idle. Mobile data needs no lock.
 */
object PlaybackLocks {
    private const val CHANNEL = "dev.cybertempo.music_app/locks"
    private const val TAG = "music_app:playback"

    private var wake: PowerManager.WakeLock? = null
    private var wifi: WifiManager.WifiLock? = null

    fun register(context: Context, messenger: BinaryMessenger) {
        MethodChannel(messenger, CHANNEL).setMethodCallHandler { call, result ->
            when (call.method) {
                "acquire" -> { acquire(context); result.success(null) }
                "release" -> { release(); result.success(null) }
                else -> result.notImplemented()
            }
        }
    }

    @Synchronized
    private fun acquire(context: Context) {
        val w = wake ?: (context.getSystemService(Context.POWER_SERVICE) as PowerManager)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, TAG)
            .also { it.setReferenceCounted(false); wake = it }
        if (!w.isHeld) w.acquire()

        val f = wifi ?: run {
            val wm = context.getSystemService(Context.WIFI_SERVICE) as WifiManager
            val mode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                WifiManager.WIFI_MODE_FULL_LOW_LATENCY
            } else {
                @Suppress("DEPRECATION")
                WifiManager.WIFI_MODE_FULL_HIGH_PERF
            }
            wm.createWifiLock(mode, TAG).also { it.setReferenceCounted(false); wifi = it }
        }
        if (!f.isHeld) f.acquire()
    }

    @Synchronized
    private fun release() {
        wake?.takeIf { it.isHeld }?.release()
        wifi?.takeIf { it.isHeld }?.release()
    }
}
