package dev.cybertempo.xendale

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel
import kotlin.concurrent.thread

/**
 * Saves a text in a file where the listener wants it, through Android's own "Save to"
 * screen, so it needs no storage permission. Answers true once the file is written and
 * false if they cancel.
 */
object SaveFileChannel {
    private const val CHANNEL = "dev.cybertempo.xendale/save_file"
    private const val REQUEST = 0x5AF

    private class Pending(val text: String, val result: MethodChannel.Result)

    private var pending: Pending? = null

    fun register(activity: Activity, messenger: BinaryMessenger) {
        MethodChannel(messenger, CHANNEL).setMethodCallHandler { call, result ->
            val name = call.argument<String>("name")
            val text = call.argument<String>("text")
            when {
                call.method != "save" -> result.notImplemented()
                name == null || text == null ->
                    result.error("bad_args", "name and text are required", null)
                else -> ask(activity, name, call.argument<String>("type"), Pending(text, result))
            }
        }
    }

    private fun ask(activity: Activity, name: String, type: String?, next: Pending) {
        // A question that was never answered, e.g. because the screen was closed.
        pending?.result?.success(false)
        pending = next
        try {
            @Suppress("DEPRECATION") // The replacement needs an activity of another kind.
            activity.startActivityForResult(
                Intent(Intent.ACTION_CREATE_DOCUMENT)
                    .addCategory(Intent.CATEGORY_OPENABLE)
                    .setType(type ?: "text/plain")
                    .putExtra(Intent.EXTRA_TITLE, name),
                REQUEST,
            )
        } catch (e: ActivityNotFoundException) {
            pending = null
            next.result.error("no_picker", e.message, null)
        }
    }

    /** False if the answer is to somebody else's question. */
    fun onActivityResult(activity: Activity, request: Int, code: Int, data: Intent?): Boolean {
        if (request != REQUEST) return false
        val asked = pending ?: return true
        pending = null
        val to = data?.data
        if (code != Activity.RESULT_OK || to == null) {
            asked.result.success(false)
            return true
        }
        write(activity, to, asked)
        return true
    }

    private fun write(activity: Activity, to: Uri, asked: Pending) {
        val resolver = activity.applicationContext.contentResolver
        val main = Handler(Looper.getMainLooper())
        // The place can be a slow one, such as a cloud folder.
        thread(name = "save-file") {
            val failed = try {
                val out = resolver.openOutputStream(to, "wt")
                    ?: throw java.io.IOException("the file can't be opened")
                out.use { it.write(asked.text.toByteArray()) }
                null
            } catch (e: Exception) {
                e
            }
            main.post {
                if (failed == null) {
                    asked.result.success(true)
                } else {
                    asked.result.error("not_saved", failed.message, null)
                }
            }
        }
    }
}
