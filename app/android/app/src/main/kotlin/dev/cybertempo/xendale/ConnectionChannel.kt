package dev.cybertempo.xendale

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.Handler
import android.os.Looper
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel

/**
 * Tells the app whether the phone is on mobile data, now ("mobile") and whenever that
 * changes ("changed"), for data saver. Wi-Fi the system counts as limited, such as
 * another phone's hotspot, counts too. Reads nothing else about the network.
 */
object ConnectionChannel {
    private const val CHANNEL = "dev.cybertempo.xendale/connection"

    private val main = Handler(Looper.getMainLooper())
    private var callback: ConnectivityManager.NetworkCallback? = null

    fun register(context: Context, messenger: BinaryMessenger) {
        val network = context.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
        val channel = MethodChannel(messenger, CHANNEL)
        channel.setMethodCallHandler { call, result ->
            when (call.method) {
                "mobile" -> result.success(
                    network.getNetworkCapabilities(network.activeNetwork)?.let { isMobile(it) } ?: false
                )
                else -> result.notImplemented()
            }
        }
        // A restarted app registers again: replace the old listener, don't add one.
        callback?.let { network.unregisterNetworkCallback(it) }
        callback = object : ConnectivityManager.NetworkCallback() {
            private var last: Boolean? = null

            // Called often (signal strength changes too); only a real change is sent.
            // Losing the connection isn't one: nothing downloads then anyway.
            override fun onCapabilitiesChanged(n: Network, now: NetworkCapabilities) {
                val mobile = isMobile(now)
                main.post {
                    if (mobile != last) {
                        last = mobile
                        channel.invokeMethod("changed", mobile)
                    }
                }
            }
        }.also { network.registerDefaultNetworkCallback(it) }
    }

    private fun isMobile(c: NetworkCapabilities): Boolean =
        c.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) ||
            !c.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
}
