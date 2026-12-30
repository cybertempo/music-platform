package dev.cybertempo.xendale

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel

/**
 * Tells the app which speaker or headphones music comes out of, now ("current") and
 * whenever a device connects or disconnects ("changed"), so each can have its own
 * tuning. Also says how far the music volume is below full ("volumeDb"), for the
 * loudness warnings, and reads and sets its step ("volume", "setVolume") for the hearing
 * check. Needs no permission. Sends the device's name, never its address.
 */
object OutputChannel {
    private const val CHANNEL = "dev.cybertempo.xendale/output"

    /** The system announces a new device slightly before it moves the music there. */
    private const val SETTLE_MS = 700L
    private const val SILENT_DB = -120.0

    private val main = Handler(Looper.getMainLooper())
    private var callback: AudioDeviceCallback? = null

    fun register(context: Context, messenger: BinaryMessenger) {
        val audio = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
        val channel = MethodChannel(messenger, CHANNEL)
        channel.setMethodCallHandler { call, result ->
            when (call.method) {
                "current" -> result.success(current(audio))
                "volumeDb" -> result.success(volumeDb(audio))
                "volume" -> result.success(
                    mapOf(
                        "output" to current(audio)["id"],
                        "step" to audio.getStreamVolume(AudioManager.STREAM_MUSIC),
                        "top" to audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC),
                    ),
                )
                "setVolume" -> try {
                    audio.setStreamVolume(AudioManager.STREAM_MUSIC, call.arguments as Int, 0)
                    result.success(null)
                } catch (e: SecurityException) {
                    result.error("refused", e.message, null) // "Do not disturb" can forbid it.
                }
                else -> result.notImplemented()
            }
        }
        // A restarted app registers again: replace the old listener, don't add one.
        callback?.let(audio::unregisterAudioDeviceCallback)
        val report = Runnable { channel.invokeMethod("changed", current(audio)) }
        callback = object : AudioDeviceCallback() {
            override fun onAudioDevicesAdded(added: Array<out AudioDeviceInfo>) = settle()
            override fun onAudioDevicesRemoved(removed: Array<out AudioDeviceInfo>) = settle()
            private fun settle() {
                main.removeCallbacks(report)
                main.postDelayed(report, SETTLE_MS)
            }
        }.also { audio.registerAudioDeviceCallback(it, main) }
    }

    private fun volumeDb(audio: AudioManager): Double? {
        val stream = AudioManager.STREAM_MUSIC
        val step = audio.getStreamVolume(stream)
        if (step == 0 || audio.isStreamMute(stream)) return SILENT_DB
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) return null
        val type = device(audio)?.type ?: return null
        return try {
            val top = audio.getStreamVolumeDb(stream, audio.getStreamMaxVolume(stream), type)
            (audio.getStreamVolumeDb(stream, step, type) - top).toDouble()
        } catch (_: IllegalArgumentException) {
            null // Not a type the system has a volume curve for.
        }.takeIf { it?.isNaN() != true }
    }

    private fun current(audio: AudioManager): Map<String, String> {
        val device = device(audio)
        val name = device?.productName?.toString()?.trim().orEmpty()
        return when (val kind = device?.let { kind(it.type) }) {
            // A plug says nothing about what is on it, so all wired headphones share one.
            "headphones" -> output("headphones", "Wired headphones", kind)
            null, "speaker" -> output("speaker", "Phone speaker", "speaker")
            else -> output("$kind:$name", name.ifEmpty { unnamed(kind) }, kind)
        }
    }

    private fun device(audio: AudioManager): AudioDeviceInfo? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            // The system's own answer, right even if the listener switched by hand.
            val music = AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                .build()
            audio.getAudioDevicesForAttributes(music).firstOrNull()
        } else {
            // Older phones don't say; this is the order they pick in.
            audio.getDevices(AudioManager.GET_DEVICES_OUTPUTS)
                .filter { kind(it.type) != null }
                .minByOrNull { ORDER.indexOf(kind(it.type)) }
        }

    private fun output(id: String, name: String, kind: String) =
        mapOf("id" to id, "name" to name, "kind" to kind)

    private fun unnamed(kind: String): String = when (kind) {
        "bluetooth" -> "Bluetooth device"
        "usb" -> "USB audio"
        else -> "HDMI output"
    }

    private val ORDER = listOf("bluetooth", "usb", "headphones", "hdmi", "speaker")

    private fun kind(type: Int): String? = when (type) {
        AudioDeviceInfo.TYPE_BLUETOOTH_A2DP,
        AudioDeviceInfo.TYPE_BLE_HEADSET,
        AudioDeviceInfo.TYPE_BLE_SPEAKER,
        AudioDeviceInfo.TYPE_HEARING_AID -> "bluetooth"
        AudioDeviceInfo.TYPE_USB_HEADSET,
        AudioDeviceInfo.TYPE_USB_DEVICE,
        AudioDeviceInfo.TYPE_USB_ACCESSORY -> "usb"
        AudioDeviceInfo.TYPE_WIRED_HEADSET,
        AudioDeviceInfo.TYPE_WIRED_HEADPHONES,
        AudioDeviceInfo.TYPE_LINE_ANALOG -> "headphones"
        AudioDeviceInfo.TYPE_HDMI,
        AudioDeviceInfo.TYPE_HDMI_ARC,
        AudioDeviceInfo.TYPE_HDMI_EARC -> "hdmi"
        AudioDeviceInfo.TYPE_BUILTIN_SPEAKER -> "speaker"
        else -> null
    }
}
