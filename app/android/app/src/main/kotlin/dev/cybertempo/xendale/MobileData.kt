package dev.cybertempo.xendale

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Handler
import android.os.Looper
import java.io.IOException
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import okhttp3.Dns
import okhttp3.OkHttpClient

/**
 * The phone's mobile data, used for a song while the phone itself stays on Wi-Fi. Only when
 * the engine asks for it: YouTube refused the Wi-Fi and the listener allowed this.
 *
 * Android keeps mobile data asleep on Wi-Fi. Asking wakes it, and it is let go a few
 * minutes after the last use. Needs only CHANGE_NETWORK_STATE, which Android grants without
 * asking.
 */
internal object MobileData {
    private const val WAKE_MS = 8_000L
    /** A 1 MiB piece lasts about a minute, so this holds between two of them. */
    private const val IDLE_MS = 3 * 60_000L

    private val main = Handler(Looper.getMainLooper())
    private var manager: ConnectivityManager? = null
    private var held: Held? = null
    private val letGo = Runnable { release() }

    private class Held(val base: OkHttpClient) : ConnectivityManager.NetworkCallback() {
        val answered = CountDownLatch(1)
        @Volatile var gone = false
        @Volatile private var over: Pair<Network, OkHttpClient>? = null

        fun client(): OkHttpClient? = over?.second

        override fun onAvailable(network: Network) {
            // Names are looked up there too: the Wi-Fi's servers may answer differently.
            over = network to base.newBuilder()
                .socketFactory(network.socketFactory)
                .dns(object : Dns {
                    override fun lookup(hostname: String) =
                        network.getAllByName(hostname).toList()
                })
                .build()
            answered.countDown()
        }

        override fun onLost(network: Network) {
            if (over?.first == network) over = null
        }

        override fun onUnavailable() {
            gone = true
            answered.countDown()
        }
    }

    fun attach(context: Context) {
        manager = context.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
    }

    /** [base], but over mobile data. Waits for it to wake, so never on the UI thread. */
    fun client(base: OkHttpClient): OkHttpClient {
        val manager = manager ?: throw IOException("mobile data isn't set up")
        if (!otherWayOut(manager)) throw IOException("mobile data isn't another way out")
        val request = synchronized(this) {
            main.removeCallbacks(letGo)
            main.postDelayed(letGo, IDLE_MS)
            held?.takeUnless { it.gone } ?: ask(manager, base).also { held = it }
        }
        request.answered.await(WAKE_MS + 1_000, TimeUnit.MILLISECONDS)
        return request.client() ?: throw IOException("no mobile data")
    }

    private fun ask(manager: ConnectivityManager, base: OkHttpClient): Held {
        val request = NetworkRequest.Builder()
            .addTransportType(NetworkCapabilities.TRANSPORT_CELLULAR)
            .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            // Abroad it can be expensive.
            .addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_ROAMING)
            .build()
        val next = Held(base)
        try {
            manager.requestNetwork(request, next, main, WAKE_MS.toInt())
        } catch (e: RuntimeException) {
            throw IOException("mobile data was refused", e)
        }
        return next
    }

    /** Not on mobile data already, and never around a VPN. */
    private fun otherWayOut(manager: ConnectivityManager): Boolean {
        val now = manager.getNetworkCapabilities(manager.activeNetwork) ?: return false
        return !now.hasTransport(NetworkCapabilities.TRANSPORT_VPN) &&
            !now.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR)
    }

    @Synchronized
    private fun release() {
        val old = held ?: return
        held = null
        try {
            manager?.unregisterNetworkCallback(old)
        } catch (_: IllegalArgumentException) {
            // It was never available, so Android dropped it already.
        }
    }
}
