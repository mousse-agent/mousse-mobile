package work.mousse.mobile

import android.content.Context
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.os.Handler
import android.os.Looper
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import uniffi.mousse_mobile_core.MobileSessions

internal class SessionSignals(context: Context, private val sessions: MobileSessions) :
    DefaultLifecycleObserver {
    private val connectivity = context.getSystemService(ConnectivityManager::class.java)
    private val main = Handler(Looper.getMainLooper())
    private var changes: ConnectivityManager.NetworkCallback? = null

    override fun onStart(owner: LifecycleOwner) {
        val callback = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) = changed()
            override fun onLost(network: Network) = changed()
            override fun onLinkPropertiesChanged(network: Network, properties: LinkProperties) = changed()

            private fun changed() {
                main.post {
                    if (changes === this) sessions.networkChanged()
                }
            }
        }
        changes = callback
        connectivity.registerDefaultNetworkCallback(callback)
        runCatching { sessions.setForeground(true) }
    }

    override fun onStop(owner: LifecycleOwner) {
        val callback = changes
        changes = null
        callback?.let(connectivity::unregisterNetworkCallback)
        runCatching { sessions.setForeground(false) }
    }

    override fun onDestroy(owner: LifecycleOwner) {
        sessions.close()
    }
}
