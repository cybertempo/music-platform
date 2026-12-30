package dev.cybertempo.xendale

import java.io.IOException
import org.schabi.newpipe.extractor.ServiceList
import org.schabi.newpipe.extractor.downloader.Downloader
import org.schabi.newpipe.extractor.linkhandler.LinkHandler
import org.schabi.newpipe.extractor.services.youtube.extractors.YoutubeStreamExtractor

/**
 * A song's page, fetched only as far as its audio.
 *
 * NewPipeExtractor 0.27.1 asks YouTube five things for each song, one after the other. The
 * second answer has the audio links. The other three are about the video's page (pictures,
 * dates, related videos), which the app never uses, so this stops once the links are there:
 * songs start sooner, and YouTube is asked less.
 *
 * Check this when NewPipeExtractor is updated: it relies on the player's answer that has the
 * links being the first one.
 */
internal class SoundOnly(link: LinkHandler) : YoutubeStreamExtractor(ServiceList.YouTube, link) {

    override fun onFetchPage(downloader: Downloader) {
        val progress = Progress()
        current.set(progress)
        try {
            super.onFetchPage(downloader)
        } catch (e: Exception) {
            // Anything else went wrong with the audio itself.
            if (!progress.stopped || generateSequence<Throwable>(e) { it.cause }.none { it is Enough }) {
                throw e
            }
        } finally {
            current.remove()
        }
    }

    private class Progress {
        var hasAudio = false
        var stopped = false
    }

    private class Enough : IOException("the audio links are there already")

    companion object {
        /** The lookup running on this thread, if it is one of these. */
        private val current = ThreadLocal<Progress>()

        /** Called by the downloader. Ends the lookup if the audio links are there. */
        fun beforeRequest() {
            val progress = current.get() ?: return
            if (progress.hasAudio) {
                progress.stopped = true
                throw Enough()
            }
        }

        /** Called by the downloader after each answer. */
        fun answered(url: String) {
            if (url.contains("/youtubei/v1/player?")) current.get()?.hasAudio = true
        }
    }
}
