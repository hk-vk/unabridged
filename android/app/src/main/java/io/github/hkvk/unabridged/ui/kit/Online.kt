package io.github.hkvk.unabridged.ui.kit

import android.net.ConnectivityManager
import android.net.Network
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.platform.LocalContext

/** Whether the phone has a connection, as it changes. */
@Composable
fun rememberOnline(): Boolean {
    val context = LocalContext.current
    val online by produceState(true, context) {
        val manager = context.getSystemService(ConnectivityManager::class.java)
        val follow = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) {
                value = true
            }

            override fun onLost(network: Network) {
                value = false
            }
        }
        value = manager.activeNetwork != null
        manager.registerDefaultNetworkCallback(follow)
        awaitDispose { manager.unregisterNetworkCallback(follow) }
    }
    return online
}
