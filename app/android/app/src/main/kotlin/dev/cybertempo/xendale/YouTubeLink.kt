package dev.cybertempo.xendale

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel

/** Opens a song's public YouTube page in the app the listener picks: YouTube or a browser. */
object YouTubeLink {
    private const val CHANNEL = "dev.cybertempo.xendale/youtube_link"
    private val VIDEO_ID = Regex("^[A-Za-z0-9_-]{11}$")

    fun register(activity: Activity, messenger: BinaryMessenger) {
        MethodChannel(messenger, CHANNEL).setMethodCallHandler { call, result ->
            val id = call.argument<String>("id").orEmpty()
            when {
                call.method != "open" -> result.notImplemented()
                !VIDEO_ID.matches(id) -> result.success(false)
                else -> result.success(open(activity, id))
            }
        }
    }

    private fun open(activity: Activity, id: String): Boolean {
        val page = Intent(Intent.ACTION_VIEW, Uri.parse("https://www.youtube.com/watch?v=$id"))
            .addCategory(Intent.CATEGORY_BROWSABLE)
        return try {
            // Always asks. Android would otherwise open the YouTube app straight away.
            activity.startActivity(Intent.createChooser(page, null))
            true
        } catch (_: ActivityNotFoundException) {
            false
        }
    }
}
