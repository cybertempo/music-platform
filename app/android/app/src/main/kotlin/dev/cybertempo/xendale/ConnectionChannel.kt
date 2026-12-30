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
 * Tells the app whether the phone has a network, and which kind, now ("current") and
 * after every change ("changed"). A song that stopped then goes on as soon as there is a
 * network again, instead of trying in vain. Data saver needs to know whether it is a
 * "limited" one: mobile data, or Wi-Fi the system counts as limited, such as another
 * phone's hotspot. Needs only ACCESS_NETWORK_STATE, which Android
 * grants without asking. No names or addresses are read.
 */
object ConnectionChannel {
    private const val CHANNEL = "dev.cybertempo.xendale/connection"

    private val main = Handler(Looper.getMainLooper())
    private var callback: ConnectivityManager.NetworkCallback? = null
    private var last: Map<String, Any>? = null

    fun register(context: Context, messenger: BinaryMessenger) {
        val manager =
            context.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
        val channel = MethodChannel(messenger, CHANNEL)
        channel.setMethodCallHandler { call, result ->
            when (call.method) {
                "current" -> result.success(
                    manager.activeNetwork.let { describe(it, manager.getNetworkCapabilities(it)) },
                )
                else -> result.notImplemented()
            }
        }
        // A restarted app registers again: replace the old listener, don't add one.
        callback?.let {
            try {
                manager.unregisterNetworkCallback(it)
            } catch (_: IllegalArgumentException) {
                // Not registered after all.
            }
        }
        last = null
        fun tell(now: Map<String, Any>) {
            // Signal strength counts as a change of capabilities; it isn't one here.
            if (now == last) return
            last = now
            channel.invokeMethod("changed", now)
        }
        // About the network apps use by default. It is only lost when no other takes over.
        val listener = object : ConnectivityManager.NetworkCallback() {
            override fun onCapabilitiesChanged(network: Network, c: NetworkCapabilities) =
                tell(describe(network, c))

            override fun onLost(network: Network) = tell(describe(null, null))
        }
        try {
            manager.registerDefaultNetworkCallback(listener, main)
            callback = listener
        } catch (_: RuntimeException) {
            // Too many listeners on this phone: the app then retries on a timer only.
            callback = null
        }
    }

    /**
     * "id" tells one Wi-Fi from the next. It is a number Android makes up for each
     * connection, and says nothing about the network.
     */
    private fun describe(network: Network?, c: NetworkCapabilities?): Map<String, Any> {
        val id = network?.networkHandle?.toString().orEmpty()
        if (c == null) return mapOf("online" to false, "kind" to "none", "id" to id)
        val kinds = KINDS.filter { c.hasTransport(it.first) }.map { it.second }
        // A VPN takes over the kinds of the network it runs on, so one that is alone has
        // none: the tunnel is up, but nothing carries it.
        val online = kinds != listOf(VPN)
        val name = when {
            !online -> "none + $VPN"
            kinds.isEmpty() -> "other"
            else -> kinds.joinToString(" + ")
        }
        return mapOf(
            "online" to online,
            "kind" to name,
            "limited" to isLimited(c),
            "id" to id,
        )
    }

    private fun isLimited(c: NetworkCapabilities): Boolean =
        c.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) ||
            !c.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)

    private const val VPN = "VPN"
    private val KINDS = listOf(
        NetworkCapabilities.TRANSPORT_WIFI to "Wi-Fi",
        NetworkCapabilities.TRANSPORT_CELLULAR to "mobile data",
        NetworkCapabilities.TRANSPORT_ETHERNET to "cable",
        NetworkCapabilities.TRANSPORT_BLUETOOTH to "Bluetooth",
        NetworkCapabilities.TRANSPORT_USB to "USB",
        NetworkCapabilities.TRANSPORT_VPN to VPN,
    )
}
