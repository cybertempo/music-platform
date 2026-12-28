package dev.cybertempo.xendale

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel
import java.io.File

/**
 * Hands a downloaded, already verified update to Android's own installer.
 *
 * [UpdateCheck] first makes sure that it is a newer version of this app. Android
 * always shows its confirmation screen, and it refuses the update unless it's signed
 * with the same key as the installed app, so a tampered file can't replace the app.
 */
object UpdateInstaller {
    private const val CHANNEL = "dev.cybertempo.xendale/update"

    fun register(activity: Activity, messenger: BinaryMessenger) {
        MethodChannel(messenger, CHANNEL).setMethodCallHandler { call, result ->
            when (call.method) {
                "install" -> {
                    val path = call.argument<String>("path")
                    if (path == null) {
                        result.error("bad_args", "path is required", null)
                        return@setMethodCallHandler
                    }
                    try {
                        result.success(install(activity, File(path)))
                    } catch (e: Exception) {
                        result.error("install_failed", e.message, null)
                    }
                }
                else -> result.notImplemented()
            }
        }
    }

    /**
     * "started", "needs_permission" after opening the "install unknown apps" switch, or
     * why the file was refused (see [UpdateCheck]).
     */
    private fun install(activity: Activity, file: File): String {
        // Only what the updater put in the app's own folder, which no other app can change.
        val updates = File(activity.cacheDir, "updates").canonicalFile
        if (file.canonicalFile.parentFile != updates) return "refused_unreadable"
        UpdateCheck.refusal(activity, file)?.let { return it }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
            !activity.packageManager.canRequestPackageInstalls()
        ) {
            activity.startActivity(
                Intent(
                    Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:${activity.packageName}"),
                ),
            )
            return "needs_permission"
        }
        val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.updates", file)
        activity.startActivity(
            Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "application/vnd.android.package-archive")
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            },
        )
        return "started"
    }
}
