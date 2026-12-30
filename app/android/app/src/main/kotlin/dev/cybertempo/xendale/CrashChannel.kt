package dev.cybertempo.xendale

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
 * - Android 11+ remembers why the app's process last ended: crashes no handler
 *   inside the app can catch, and also the system or the listener closing it.
 *   Every reason is passed on, because "it closed by itself" can be any of them.
 *   On Android 12+ a native crash comes with its full record (a tombstone, see
 *   tombstone.dart), which must not be cut: the thread that crashed can be last.
 * - A Java/Kotlin crash also writes its stack trace to files/crash/jvm-last.txt
 *   before Android's own handler runs.
 */
internal object CrashChannel {
    private const val CHANNEL = "dev.cybertempo.xendale/crash"
    private const val MAX_TRACE = 16 * 1024
    /** Far above a real tombstone; only guards against a runaway file. */
    private const val MAX_TOMBSTONE = 8 * 1024 * 1024
    private var installed = false

    fun register(context: Context, messenger: BinaryMessenger) {
        installJvmHandler(context.applicationContext)
        MethodChannel(messenger, CHANNEL).setMethodCallHandler { call, result ->
            when (call.method) {
                "device" -> result.success(device(context))
                "recentExits" -> result.success(recentExits(context))
                "tombstone" -> result.success(
                    tombstone(context, call.argument<Number>("timeMs")?.toLong()),
                )
                else -> result.notImplemented()
            }
        }
    }

    /** For the system information: which phone, not whose. */
    private fun device(context: Context): Map<String, Any> = mapOf(
        "model" to "${Build.MANUFACTURER} ${Build.MODEL}",
        "system" to "Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT})",
        "processor" to Build.SUPPORTED_ABIS.firstOrNull().orEmpty(),
        "freeBytes" to context.filesDir.usableSpace,
    )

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

    private fun exits(context: Context): List<ApplicationExitInfo> {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return emptyList()
        val am = context.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager
        return try {
            am.getHistoricalProcessExitReasons(context.packageName, 0, 10)
        } catch (_: Throwable) {
            emptyList()
        }
    }

    private fun recentExits(context: Context): List<Map<String, Any?>> =
        exits(context).map { info ->
            mapOf(
                "timeMs" to info.timestamp,
                "kind" to kind(info.reason),
                "reason" to info.reason,
                "status" to info.status,
                "importance" to info.importance,
                "pssKb" to info.pss,
                "rssKb" to info.rss,
                "description" to info.description,
                "trace" to if (info.reason == ApplicationExitInfo.REASON_ANR) {
                    read(info, MAX_TRACE)?.toString(Charsets.UTF_8)
                } else {
                    null
                },
            )
        }

    /** The full record of the native crash at [timeMs], for tombstone.dart to read. */
    private fun tombstone(context: Context, timeMs: Long?): ByteArray? =
        exits(context)
            .firstOrNull {
                it.timestamp == timeMs && it.reason == ApplicationExitInfo.REASON_CRASH_NATIVE
            }
            ?.let { read(it, MAX_TOMBSTONE) }

    /** Names for Dart. Newer Android versions can add reasons, passed on by number. */
    private fun kind(reason: Int): String = when (reason) {
        ApplicationExitInfo.REASON_CRASH -> "java"
        ApplicationExitInfo.REASON_CRASH_NATIVE -> "native"
        ApplicationExitInfo.REASON_ANR -> "not_responding"
        ApplicationExitInfo.REASON_LOW_MEMORY -> "low_memory"
        ApplicationExitInfo.REASON_EXCESSIVE_RESOURCE_USAGE -> "resource_use"
        ApplicationExitInfo.REASON_SIGNALED -> "signal"
        ApplicationExitInfo.REASON_DEPENDENCY_DIED -> "dependency_died"
        ApplicationExitInfo.REASON_INITIALIZATION_FAILURE -> "start_failed"
        ApplicationExitInfo.REASON_EXIT_SELF -> "exit_self"
        ApplicationExitInfo.REASON_PERMISSION_CHANGE -> "permission_change"
        ApplicationExitInfo.REASON_USER_REQUESTED -> "user"
        ApplicationExitInfo.REASON_USER_STOPPED -> "user_stopped"
        FREEZER -> "freezer"
        PACKAGE_STATE_CHANGE, PACKAGE_UPDATED -> "app_updated"
        else -> "other"
    }

    // ApplicationExitInfo's names for these are newer than Android 11.
    private const val FREEZER = 14
    private const val PACKAGE_STATE_CHANGE = 15
    private const val PACKAGE_UPDATED = 16

    private fun read(info: ApplicationExitInfo, max: Int): ByteArray? = try {
        info.traceInputStream?.use { it.readNBytesCompat(max) }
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
