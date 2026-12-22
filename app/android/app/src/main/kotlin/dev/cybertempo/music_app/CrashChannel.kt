package dev.cybertempo.music_app

import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.content.Context
import android.os.Build
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel
import java.io.File
import java.io.PrintWriter
import java.io.StringWriter

/**
 * Crash history for the in-app crash report. Nothing leaves the phone: the
 * listener copies the report and pastes it themselves.
 *
 * - Android 11+ remembers why the app's process last ended (a Java crash, a
 *   native crash, "not responding"), including a native crash's trace on
 *   Android 12+. That covers crashes no handler inside the app can catch.
 * - A Java/Kotlin crash also writes its stack trace to files/crash/jvm-last.txt
 *   before Android's own handler runs.
 */
internal object CrashChannel {
    private const val CHANNEL = "dev.cybertempo.music_app/crash"
    private const val MAX_TRACE = 16 * 1024
    private var installed = false

    fun register(context: Context, messenger: BinaryMessenger) {
        installJvmHandler(context.applicationContext)
        MethodChannel(messenger, CHANNEL).setMethodCallHandler { call, result ->
            when (call.method) {
                "recentExits" -> result.success(recentExits(context))
                else -> result.notImplemented()
            }
        }
    }

    private fun installJvmHandler(context: Context) {
        if (installed) return
        installed = true
        val previous = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, e ->
            try {
                val sw = StringWriter()
                e.printStackTrace(PrintWriter(sw))
                val dir = File(context.filesDir, "crash").apply { mkdirs() }
                File(dir, "jvm-last.txt").writeText(
                    "time=${System.currentTimeMillis()}\nthread=${thread.name}\n" +
                        sw.toString().take(MAX_TRACE),
                )
            } catch (_: Throwable) {
                // Never let the crash recorder hide the crash.
            }
            previous?.uncaughtException(thread, e)
        }
    }

    private fun recentExits(context: Context): List<Map<String, Any?>> {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return emptyList()
        val am = context.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager
        return try {
            am.getHistoricalProcessExitReasons(context.packageName, 0, 10)
                .filter {
                    it.reason == ApplicationExitInfo.REASON_CRASH ||
                        it.reason == ApplicationExitInfo.REASON_CRASH_NATIVE ||
                        it.reason == ApplicationExitInfo.REASON_ANR
                }
                .map { info ->
                    mapOf(
                        "timeMs" to info.timestamp,
                        "kind" to when (info.reason) {
                            ApplicationExitInfo.REASON_CRASH -> "java"
                            ApplicationExitInfo.REASON_CRASH_NATIVE -> "native"
                            else -> "not_responding"
                        },
                        "description" to info.description,
                        "trace" to trace(info),
                    )
                }
        } catch (_: Throwable) {
            emptyList()
        }
    }

    private fun trace(info: ApplicationExitInfo): String? = try {
        info.traceInputStream?.use { s ->
            val bytes = s.readNBytesCompat(MAX_TRACE)
            // Native traces are binary tombstones on some versions: keep only text.
            String(bytes, Charsets.UTF_8).takeIf { t -> t.count { it == '\u0000' } < 8 }
        }
    } catch (_: Throwable) {
        null
    }

    private fun java.io.InputStream.readNBytesCompat(n: Int): ByteArray {
        val out = java.io.ByteArrayOutputStream()
        val buf = ByteArray(4096)
        while (out.size() < n) {
            val r = read(buf, 0, minOf(buf.size, n - out.size()))
            if (r < 0) break
            out.write(buf, 0, r)
        }
        return out.toByteArray()
    }
}
