package io.github.hkvk.unabridged.ui.settings

import androidx.activity.compose.LocalActivity
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.audible.Discord
import io.github.hkvk.unabridged.audible.Sharing
import kotlinx.coroutines.launch

/** The connection to Discord, kept up to date while it can be seen. */
@Composable
fun DiscordSettings(discord: Discord, onCustomize: () -> Unit) {
    val sharing by discord.sharing.collectAsStateWithLifecycle()
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(lifecycle) { lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) { discord.watch() } }
    val activity = LocalActivity.current ?: return
    val scope = rememberCoroutineScope()
    var noBrowser by remember { mutableStateOf(false) }
    DiscordGroup(
        sharing ?: return, noBrowser,
        onSignIn = { scope.launch { noBrowser = !discord.signIn(activity) } },
        onShare = { on -> sharing?.let { discord.choose(it.choices.copy(enabled = on)) } },
        onCustomize,
    )
}

@Composable
fun DiscordGroup(sharing: Sharing, noBrowser: Boolean, onSignIn: () -> Unit, onShare: (Boolean) -> Unit, onCustomize: () -> Unit) {
    val (choices, status) = sharing
    val rows = buildList<@Composable () -> Unit> {
        if (status.user == null || status.signingIn || status.connecting || status.needsSignIn) add {
            val note = when {
                noBrowser -> "This needs a browser on your phone"
                status.connecting -> "Connecting"
                status.signingIn -> "Finish signing in in your browser. Tap to see the page again"
                status.needsSignIn -> "Discord signed you out"
                else -> status.problem ?: "Shows the book you’re listening to on your profile"
            }
            SettingsRow(R.drawable.ic_discord, if (status.needsSignIn) "Sign in to Discord again" else "Connect Discord", note = note, onClick = onSignIn)
        }
        if (status.user != null) {
            add {
                val note = if (choices.enabled) status.problem ?: "Connected as ${status.user}" else "Off. Signed in as ${status.user}"
                SwitchRow(R.drawable.ic_discord, "Share what you’re listening to", choices.enabled, note) { onShare(!choices.enabled) }
            }
            add { SettingsRow(R.drawable.ic_sort, "What it shows", onClick = onCustomize) }
        }
    }
    SettingsGroup("Discord", rows)
}
