package dev.cybertempo.xendale

import java.util.concurrent.TimeUnit
import okhttp3.OkHttpClient
import okhttp3.RequestBody.Companion.toRequestBody
import org.schabi.newpipe.extractor.downloader.Downloader
import org.schabi.newpipe.extractor.downloader.Request
import org.schabi.newpipe.extractor.downloader.Response
import org.schabi.newpipe.extractor.exceptions.ReCaptchaException

/** OkHttp transport for NewPipeExtractor. Same settings as the phone test that passed. */
internal class OkDownloader : Downloader() {
    override fun execute(request: Request): Response {
        val body = request.dataToSend()?.toRequestBody()
        val builder = okhttp3.Request.Builder()
            .method(request.httpMethod(), body)
            .url(request.url())
            .addHeader("User-Agent", USER_AGENT)
        for ((name, values) in request.headers()) {
            builder.removeHeader(name)
            for (v in values) builder.addHeader(name, v)
        }
        val over = if (overMobile.get() == true) MobileData.client(client) else client
        over.newCall(builder.build()).execute().use { r ->
            if (r.code == 429) {
                // NewPipe's signal for "rate limited / bot check"; mapped by the channel.
                throw ReCaptchaException("rate limited (429)", request.url())
            }
            return Response(
                r.code, r.message, r.headers.toMultimap(), r.body?.string(),
                r.request.url.toString(),
            )
        }
    }

    companion object {
        val client: OkHttpClient = OkHttpClient.Builder()
            .connectTimeout(15, TimeUnit.SECONDS)
            .readTimeout(30, TimeUnit.SECONDS)
            .build()

        /** Set while this thread looks a song up over mobile data. */
        private val overMobile = ThreadLocal<Boolean>()

        fun <T> overMobile(on: Boolean, work: () -> T): T {
            overMobile.set(on)
            try {
                return work()
            } finally {
                overMobile.remove()
            }
        }

        const val USER_AGENT =
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:128.0) Gecko/20100101 Firefox/128.0"
    }
}
