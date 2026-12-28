package io.github.hkvk.unabridged.ui.settings

import android.content.res.AssetManager
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.Appearance
import io.github.hkvk.unabridged.BuildConfig
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audible.Audible
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.pages.PageEdges
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
fun SettingsPage(app: UnabridgedApp, motion: SettingsMotion, edges: PageEdges, onSignOut: () -> Unit) {
    if (motion.shown == 0f && !motion.isOpen) return
    val colors = LocalPageColors.current
    Box(
        Modifier.fillMaxSize()
            .graphicsLayer {
                translationX = (1 - motion.shown) * size.width * 0.35f
                alpha = (motion.shown * 1.6f).coerceAtMost(1f)
            }
            // Taps must not fall through to the page below.
            .pointerInput(Unit) {}
            .background(colors.page),
        Alignment.TopCenter,
    ) {
        val inside = PaddingValues(top = (edges.top + 8).dp, bottom = (edges.bottom + 24).dp)
        when (motion.screen) {
            SettingsScreen.Main -> Main(app, motion, onSignOut, inside)
            SettingsScreen.SignIn -> SignInPage(app.audible, edges, motion::back, onDone = motion::close)
            SettingsScreen.WhatsNew -> WhatsNewPage(app.assets, motion::back, { motion.open(SettingsScreen.Feedback) }, inside)
            SettingsScreen.Feedback -> {
                val speed by app.settings.speed.collectAsStateWithLifecycle()
                FeedbackPage(speed, motion::back, inside)
            }
            SettingsScreen.Licences -> Licences(app.assets, motion, inside)
        }
    }
}

@Composable
fun SettingsTitle(text: String, onBack: () -> Unit) = Row(
    Modifier.fillMaxWidth().padding(start = 4.dp, end = 20.dp, bottom = 14.dp),
    Arrangement.spacedBy(4.dp),
    Alignment.CenterVertically,
) {
    IconButton(R.drawable.ic_arrow_left, "Back", LocalPageColors.current.ink, onBack)
    Text(text, Type.page, Modifier.semantics { heading() })
}

@Composable
private fun Main(app: UnabridgedApp, motion: SettingsMotion, onSignOut: () -> Unit, inside: PaddingValues) {
    val appearance by app.settings.appearance.collectAsStateWithLifecycle()
    LazyColumn(Modifier.widthIn(max = 560.dp).fillMaxSize(), contentPadding = inside) {
        item { SettingsTitle("Settings", motion::back) }
        item {
            Column(Modifier.padding(horizontal = 20.dp), Arrangement.spacedBy(12.dp)) {
                Text("Appearance", Type.section, Modifier.semantics { heading() })
                AppearanceChoice(appearance, app.settings::setAppearance)
                if (appearance == Appearance.Auto) Text("Follows your phone.", Type.small, color = LocalPageColors.current.soft)
            }
        }
        item { AccountRows(app, onSignIn = { motion.open(SettingsScreen.SignIn) }, onSignOut) }
        item { SpeechRows(app.readAlong.models) }
        item { LiveUpdatesRow(app) }
        item { SettingsRow("What’s new", "What changed in this version") { motion.open(SettingsScreen.WhatsNew) } }
        item { SettingsRow("Send feedback", "Tell the developer what works and what doesn’t") { motion.open(SettingsScreen.Feedback) } }
        item { SettingsRow("Licences", "The fonts, icons and code this app uses") { motion.open(SettingsScreen.Licences) } }
        item {
            Text(
                "Unabridged ${BuildConfig.VERSION_NAME}",
                Type.small,
                Modifier.padding(horizontal = 20.dp, vertical = 14.dp),
                LocalPageColors.current.soft,
            )
        }
    }
}

@Composable
private fun AccountRows(app: UnabridgedApp, onSignIn: () -> Unit, onSignOut: () -> Unit) {
    val account by app.audible.account.collectAsStateWithLifecycle()
    val fetchProblem by app.accountWork.fetchProblem.collectAsStateWithLifecycle()
    Column(Modifier.padding(top = 28.dp)) {
        Text("Audible", Type.section, Modifier.padding(horizontal = 20.dp).semantics { heading() })
        when (val current = account) {
            Account.Loading -> Text("One moment", Type.body, Modifier.padding(horizontal = 20.dp, vertical = 12.dp), LocalPageColors.current.soft)
            Account.SignedOut -> SettingsRow("Sign in to Audible", "See the books you own beside your own files", onSignIn)
            is Account.SignedIn -> {
                val who = current.name?.let { "Signed in as $it" } ?: "Signed in"
                Text("$who, ${current.store.name}", Type.body, Modifier.padding(horizontal = 20.dp, vertical = 8.dp), LocalPageColors.current.soft)
                if (fetchProblem == Problem.SignedOut) {
                    SettingsRow("Sign in again", "Audible signed you out, so it sends no new books") { app.accountWork.signOut(onSignIn) }
                }
                SettingsRow("Sign out", "Your Audible books leave this app", onSignOut)
            }
        }
    }
}

@Composable
private fun AppearanceChoice(chosen: Appearance, onChoose: (Appearance) -> Unit) {
    val colors = LocalPageColors.current
    Row(Modifier.fillMaxWidth().background(colors.fill, RoundedCornerShape(20.dp)).padding(4.dp)) {
        Appearance.entries.forEach { choice ->
            val isChosen = choice == chosen
            Box(
                Modifier.weight(1f).pressable(role = Role.RadioButton) { onChoose(choice) }
                    .semantics { selected = isChosen }
                    .then(if (isChosen) Modifier.background(colors.solid, RoundedCornerShape(16.dp)) else Modifier)
                    .heightIn(min = 48.dp),
                Alignment.Center,
            ) { Text(choice.name, Type.button, color = if (isChosen) colors.onSolid else colors.ink) }
        }
    }
}

/** Only there when something is switched off. The switches are in the phone's settings, so it looks again on return. */
@Composable
private fun LiveUpdatesRow(app: UnabridgedApp) {
    var isOn by remember { mutableStateOf(app.liveUpdates.isOn) }
    LifecycleResumeEffect(Unit) {
        isOn = app.liveUpdates.isOn
        onPauseOrDispose {}
    }
    if (isOn) return
    if (app.liveUpdates.notificationsOn) {
        SettingsRow("Turn on live updates", "Shows the sleep timer in the status bar", app.liveUpdates::openSettings)
    } else {
        SettingsRow("Turn on notifications", "Shows the sleep timer outside the app", app.liveUpdates::openSettings)
    }
}

@Composable
fun SettingsRow(label: String, note: String, onClick: () -> Unit) = Column(
    Modifier.fillMaxWidth().pressable(pressedScale = 0.98f, onClick = onClick).padding(horizontal = 20.dp, vertical = 12.dp),
) {
    Text(label, Type.button)
    Text(note, Type.small, color = LocalPageColors.current.soft)
}

@Composable
private fun Licences(assets: AssetManager, motion: SettingsMotion, inside: PaddingValues) {
    val texts by produceState(emptyList<String>()) { value = withContext(Dispatchers.IO) { readLicences(assets) } }
    LazyColumn(Modifier.widthIn(max = 640.dp).fillMaxSize(), contentPadding = inside) {
        item { SettingsTitle("Licences", motion::back) }
        items(texts) { Text(it, Type.small, Modifier.padding(start = 20.dp, end = 20.dp, bottom = 28.dp), LocalPageColors.current.soft) }
    }
}

/** Each licence in pieces of a paragraph or so, which a list can scroll smoothly. */
private fun readLicences(assets: AssetManager): List<String> = assets.list("licenses").orEmpty().flatMap { name ->
    assets.open("licenses/$name").bufferedReader().use { it.readText() }.split("\n\n").chunked(6) { it.joinToString("\n\n") }
}
