package io.github.hkvk.unabridged.audible

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import androidx.browser.customtabs.CustomTabsClient
import androidx.browser.customtabs.CustomTabsIntent
import androidx.core.net.toUri
import io.github.hkvk.unabridged.audible.bridge.BridgeException
import io.github.hkvk.unabridged.audible.bridge.DiscordChoices
import io.github.hkvk.unabridged.audible.bridge.DiscordStatus
import io.github.hkvk.unabridged.audible.bridge.Listening
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import io.github.hkvk.unabridged.audible.bridge.Discord as Connection

private const val LOOK_EVERY_MS = 1_000L

/** What the listener shares on Discord, and how the connection is doing. */
data class Sharing(val choices: DiscordChoices, val status: DiscordStatus)

/** Shows the book being listened to on the listener's Discord profile, with the desktop app's own code. */
class Discord(private val phone: Context, private val scope: CoroutineScope) {
    // One thing at a time, away from the screen: it reads and writes files.
    private val lane = Dispatchers.IO.limitedParallelism(1)
    private val connection by lazy { Connection(File(phone.noBackupFilesDir, "discord").path) }

    private val _sharing = MutableStateFlow<Sharing?>(null)

    /** Null until it has been read. */
    val sharing: StateFlow<Sharing?> = _sharing.asStateFlow()

    init {
        change {}
    }

    fun choose(choices: DiscordChoices) = change {
        try {
            it.choose(choices)
        } catch (_: BridgeException) {
            // The phone has no room for the choice, so the old one stays, and shows that it did.
        }
    }

    /** Shows [listening], or nothing. Discord only hears of it when something changed. */
    suspend fun show(listening: Listening?) = withContext(lane) { connection.show(listening) }

    /** Keeps [sharing] up to date with what the connection does by itself, while a screen shows it. */
    suspend fun watch(): Nothing {
        while (true) {
            withContext(lane) { look() }
            delay(LOOK_EVERY_MS)
        }
    }

    /**
     * Opens Discord's sign-in page over the app, or shows it again when it is still waiting. The app comes back by
     * itself once they approved there, as Android gives it no connection to finish with before. False when there is
     * no browser.
     */
    suspend fun signIn(activity: Activity): Boolean {
        val page = try {
            withContext(lane) { connection.signIn() } ?: return true
        } catch (_: BridgeException) {
            // The status says what went wrong.
            withContext(lane) { look() }
            return true
        }
        try {
            val tab = CustomTabsIntent.Builder().setShareState(CustomTabsIntent.SHARE_STATE_OFF).build()
            // Named, so an installed Discord app can't take the page instead. It wouldn't return here.
            tab.intent.setPackage(CustomTabsClient.getPackageName(activity, null))
            tab.launchUrl(activity, page.toUri())
        } catch (_: ActivityNotFoundException) {
            return false
        }
        scope.launch {
            // Both wait, minutes at most, so they can't hold up the lane.
            if (withContext(Dispatchers.IO) { connection.awaitApproval() }) comeBack(activity)
            withContext(lane) { look() }
            withContext(Dispatchers.IO) { connection.awaitSignIn() }
            withContext(lane) { look() }
        }
        return true
    }

    fun disconnect() = change { it.disconnect() }

    private fun change(work: (Connection) -> Unit) {
        scope.launch(lane) {
            work(connection)
            look()
        }
    }

    private fun look() {
        _sharing.value = Sharing(connection.choices(), connection.status())
    }

    /** Closes the browser tab, which lies over the app. */
    private fun comeBack(activity: Activity) {
        if (activity.isDestroyed) return
        activity.startActivity(Intent(activity, activity.javaClass).addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP))
    }
}
