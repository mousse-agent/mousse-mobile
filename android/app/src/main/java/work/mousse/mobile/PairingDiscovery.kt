package work.mousse.mobile

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Build
import java.net.Inet6Address
import uniffi.mousse_mobile_core.InvitationDetails
import uniffi.mousse_mobile_core.PairingAttempt

/** Resolve the names from this invitation only, then let Rust select and verify the route. */
internal class PairingDiscovery(
    context: Context,
    private val details: InvitationDetails,
    private val attempt: PairingAttempt,
) : AutoCloseable {
    private val manager = context.getSystemService(NsdManager::class.java)
    private val main = context.mainExecutorCompat()
    private val found = mutableMapOf<String, NsdServiceInfo>()
    private val pending = ArrayDeque<String>()
    private var resolving = false
    private var listening = false
    private var closed = false

    private val listener = object : NsdManager.DiscoveryListener {
        override fun onDiscoveryStarted(type: String) = Unit
        override fun onDiscoveryStopped(type: String) = Unit
        override fun onStopDiscoveryFailed(type: String, error: Int) = Unit
        override fun onStartDiscoveryFailed(type: String, error: Int) {
            main.execute { stop() }
        }

        override fun onServiceFound(info: NsdServiceInfo) {
            main.execute {
                val name = info.serviceName
                if (!closed && name in details.discoveryInstances && name !in found) {
                    found[name] = info
                    pending.addLast(name)
                    resolveNext()
                }
            }
        }

        override fun onServiceLost(info: NsdServiceInfo) {
            main.execute {
                val name = info.serviceName
                if (!closed && found.remove(name) != null) {
                    pending.remove(name)
                    attempt.updateDiscovery(name, emptyList())
                }
            }
        }
    }

    init {
        if (details.discoveryInstances.isNotEmpty()) {
            val type = details.discoveryServiceType.removeSuffix(".local.")
            listening = runCatching {
                manager.discoverServices(type, NsdManager.PROTOCOL_DNS_SD, listener)
            }.isSuccess
        }
    }

    // Older Android versions only allow one resolution at a time.
    @Suppress("DEPRECATION")
    private fun resolveNext() {
        if (closed || resolving || pending.isEmpty()) return
        val name = pending.removeFirst()
        val service = found.getValue(name)
        resolving = true
        val sent = runCatching {
            manager.resolveService(service, object : NsdManager.ResolveListener {
                override fun onResolveFailed(info: NsdServiceInfo, error: Int) {
                    main.execute { resolved(name, service, null) }
                }

                override fun onServiceResolved(info: NsdServiceInfo) {
                    main.execute { resolved(name, service, info) }
                }
            })
        }.isSuccess
        if (!sent) resolved(name, service, null)
    }

    @Suppress("DEPRECATION")
    private fun resolved(name: String, service: NsdServiceInfo, result: NsdServiceInfo?) {
        resolving = false
        if (closed) return
        if (result != null && found[name] === service) {
            val hosts = if (Build.VERSION.SDK_INT >= 34) result.hostAddresses else listOfNotNull(result.host)
            val sockets = hosts.mapNotNull { host ->
                val address = host.hostAddress ?: return@mapNotNull null
                if (host is Inet6Address) "[${address.substringBefore('%')}]:${result.port}"
                else "$address:${result.port}"
            }
            attempt.updateDiscovery(name, sockets)
        }
        resolveNext()
    }

    private fun stop() {
        if (listening) {
            listening = false
            runCatching { manager.stopServiceDiscovery(listener) }
        }
    }

    override fun close() {
        closed = true
        stop()
    }
}

private fun Context.mainExecutorCompat(): java.util.concurrent.Executor {
    val handler = android.os.Handler(mainLooper)
    return java.util.concurrent.Executor { handler.post(it) }
}
