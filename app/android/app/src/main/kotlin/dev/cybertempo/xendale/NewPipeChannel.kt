package dev.cybertempo.xendale

import android.net.Uri
import android.os.Handler
import android.os.Looper
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel
import java.io.IOException
import java.io.InterruptedIOException
import java.util.concurrent.Executors
import org.schabi.newpipe.extractor.MediaFormat
import org.schabi.newpipe.extractor.NewPipe
import org.schabi.newpipe.extractor.ServiceList
import org.schabi.newpipe.extractor.exceptions.AgeRestrictedContentException
import org.schabi.newpipe.extractor.exceptions.ContentNotAvailableException
import org.schabi.newpipe.extractor.exceptions.GeographicRestrictionException
import org.schabi.newpipe.extractor.exceptions.PaidContentException
import org.schabi.newpipe.extractor.exceptions.ParsingException
import org.schabi.newpipe.extractor.exceptions.PrivateContentException
import org.schabi.newpipe.extractor.exceptions.ReCaptchaException
import org.schabi.newpipe.extractor.exceptions.SignInConfirmNotBotException
import org.schabi.newpipe.extractor.exceptions.YoutubeMusicPremiumContentException
import org.schabi.newpipe.extractor.stream.AudioStream
import org.schabi.newpipe.extractor.stream.AudioTrackType
import org.schabi.newpipe.extractor.stream.DeliveryMethod

/**
 * Resolves YouTube video IDs to an audio stream with NewPipeExtractor, for the
 * engine's `newpipe` resolver. Replies are plain maps; Dart turns them into the
 * typed bridge DTOs. Stream URLs are returned to the engine only, never logged.
 */
internal object NewPipeChannel {
    const val CHANNEL = "dev.cybertempo.xendale/newpipe"
    const val VERSION = "newpipe/0.27.1"
    /** Range chunk size: 1 MiB chunks ran unthrottled in the phone test. */
    private const val CHUNK_BYTES = 1L shl 20
    private val VIDEO_ID = Regex("^[A-Za-z0-9_-]{11}$")

    // Never on the UI thread. Enough for the next song and a few quick taps, so the song
    // tapped last doesn't wait for the ones before it.
    private val pool = Executors.newFixedThreadPool(4)
    private val main = Handler(Looper.getMainLooper())

    @Volatile private var initialised = false

    fun register(messenger: BinaryMessenger) {
        MethodChannel(messenger, CHANNEL).setMethodCallHandler { call, result ->
            when (call.method) {
                "version" -> result.success(VERSION)
                "resolve" -> {
                    val id = call.argument<String>("id").orEmpty()
                    val codecs = call.argument<List<String>>("codecs").orEmpty()
                    val maxKbps = call.argument<Int>("maxKbps")
                    pool.execute {
                        val reply = resolve(id, codecs, maxKbps)
                        main.post { result.success(reply) }
                    }
                }
                else -> result.notImplemented()
            }
        }
    }

    private fun ensureInit() {
        if (!initialised) synchronized(this) {
            if (!initialised) {
                NewPipe.init(OkDownloader())
                initialised = true
            }
        }
    }

    internal fun resolve(id: String, codecs: List<String>, maxKbps: Int?): Map<String, Any?> {
        if (!VIDEO_ID.matches(id)) return failure("not_found", "not a YouTube video id")
        return try {
            ensureInit()
            val page = SoundOnly(ServiceList.YouTube.streamLHFactory.fromId(id))
            page.fetchPage()
            val stream = pick(page.audioStreams, codecs, maxKbps)
                ?: return failure("no_audio", "no progressive audio stream")
            describe(stream)
        } catch (e: SignInConfirmNotBotException) {
            failure("blocked_by_provider", "bot check")
        } catch (e: ReCaptchaException) {
            failure("blocked_by_provider", "captcha or 429")
        } catch (e: AgeRestrictedContentException) {
            failure("age_restricted", "age restricted")
        } catch (e: GeographicRestrictionException) {
            failure("region_blocked", "not available in this region")
        } catch (e: PrivateContentException) {
            failure("private_or_removed", "private")
        } catch (e: YoutubeMusicPremiumContentException) {
            failure("premium_only", "premium only")
        } catch (e: PaidContentException) {
            failure("premium_only", "paid content")
        } catch (e: ContentNotAvailableException) {
            failure("private_or_removed", "not available")
        } catch (e: ParsingException) {
            // YouTube changed something NewPipe doesn't understand yet.
            failure("extractor_outdated", e.javaClass.simpleName)
        } catch (e: InterruptedIOException) {
            failure("network", "timed out")
        } catch (e: IOException) {
            failure("network", e.javaClass.simpleName)
        } catch (e: Throwable) {
            // Errors too, not only exceptions: running YouTube's scripts can overflow
            // the stack or memory, and anything uncaught on this thread closes the app.
            failure("other", e.javaClass.simpleName)
        }
    }

    /**
     * Original-language progressive stream, preferring the caller's codec order,
     * then the highest bitrate under the cap.
     */
    private fun pick(streams: List<AudioStream>, codecs: List<String>, maxKbps: Int?): AudioStream? {
        val usable = streams.filter {
            it.deliveryMethod == DeliveryMethod.PROGRESSIVE_HTTP && it.isUrl &&
                codecOf(it.format) != null &&
                (it.audioTrackType == null || it.audioTrackType == AudioTrackType.ORIGINAL)
        }
        val capped = maxKbps?.let { cap -> usable.filter { it.averageBitrate in 1..cap } }
            ?.takeIf { it.isNotEmpty() }
            ?: if (maxKbps != null) listOfNotNull(usable.minByOrNull { it.averageBitrate }) else usable
        fun rank(s: AudioStream): Int {
            val i = codecs.indexOf(codecOf(s.format))
            return if (i < 0) codecs.size else i
        }
        return capped.sortedWith(compareBy<AudioStream> { rank(it) }.thenByDescending { it.averageBitrate })
            .firstOrNull()
    }

    private fun codecOf(f: MediaFormat?): String? = when (f) {
        MediaFormat.WEBMA, MediaFormat.WEBMA_OPUS, MediaFormat.OPUS -> "opus"
        MediaFormat.M4A -> "aac"
        MediaFormat.MP3 -> "mp3"
        MediaFormat.OGG -> "vorbis"
        else -> null
    }

    private fun containerOf(f: MediaFormat?): String = when (f) {
        MediaFormat.WEBMA, MediaFormat.WEBMA_OPUS -> "webm"
        MediaFormat.M4A -> "m4a"
        MediaFormat.OPUS, MediaFormat.OGG -> "ogg"
        MediaFormat.MP3 -> "mp3"
        else -> "other"
    }

    private fun describe(s: AudioStream): Map<String, Any?> {
        val url = s.content
        val uri = Uri.parse(url)
        val length = s.itagItem?.contentLength?.takeIf { it > 0 }
            ?: uri.getQueryParameter("clen")?.toLongOrNull()
        val expiresMs = uri.getQueryParameter("expire")?.toLongOrNull()?.times(1000)
        return mapOf(
            "ok" to true,
            "url" to url,
            "headers" to mapOf("User-Agent" to OkDownloader.USER_AGENT),
            "codec" to codecOf(s.format),
            "container" to containerOf(s.format),
            "bitrateKbps" to s.averageBitrate.takeIf { it > 0 },
            "contentLength" to length,
            "expiresAtUnixMs" to expiresMs,
            // Without a length the cache can't chunk; fetch in one go instead.
            "chunkBytes" to if (length != null) CHUNK_BYTES else null,
            "resolvedBy" to VERSION,
        )
    }

    private fun failure(kind: String, message: String) =
        mapOf("ok" to false, "failure" to kind, "message" to message)
}
