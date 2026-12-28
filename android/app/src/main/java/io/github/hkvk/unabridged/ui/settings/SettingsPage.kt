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
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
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
import androidx.compose.ui.platform.LocalContext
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
import io.github.hkvk.unabridged.ui.sheet.Sheet
import io.github.hkvk.unabridged.ui.sheet.SheetState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** The desktop app's. */
private const val SPONSOR_URL = "https://github.com/sponsors/hk-vk"

@Composable
fun SettingsPage(app: UnabridgedApp, motion: SettingsMotion, edges: PageEdges, sheet: SheetState) {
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
        val list = rememberLazyListState()
        when (motion.screen) {
            SettingsScreen.Main -> Main(app, motion, sheet, list, inside)
            SettingsScreen.SignIn -> SignInPage(app.audible, edges, motion::back, onDone = motion::close)
            SettingsScreen.Downloads -> DownloadedBooksPage(rememberDownloadedBooks(app), motion::back, { sheet.showAbout(it.id, Sheet.RemoveDownload) }, inside)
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
private fun Main(app: UnabridgedApp, motion: SettingsMotion, sheet: SheetState, list: LazyListState, inside: PaddingValues) {
    val context = LocalContext.current
    LazyColumn(Modifier.widthIn(max = 560.dp).fillMaxSize(), list, inside) {
        item { SettingsTitle("Settings", motion::back) }
        item {
            val account by app.audible.account.collectAsStateWithLifecycle()
            val fetchProblem by app.accountWork.fetchProblem.collectAsStateWithLifecycle()
            val signIn = { motion.open(SettingsScreen.SignIn) }
            AccountGroup(account, fetchProblem == Problem.SignedOut, signIn, { app.accountWork.signOut(signIn) }, { sheet.show(Sheet.SignOut) })
        }
        item {
            val appearance by app.settings.appearance.collectAsStateWithLifecycle()
            AppearanceGroup(appearance, app.settings::setAppearance)
        }
        item {
            val choices = app.readAlong.choices
            val look by choices.look.collectAsStateWithLifecycle()
            ReadAlongGroup(look, choices::setLook, { sheet.show(Sheet.Reading) }, speechRows(app.readAlong.models))
        }
        item {
            val wifiOnly by app.downloadChoices.wifiOnly.collectAsStateWithLifecycle()
            val quality by app.downloadChoices.quality.collectAsStateWithLifecycle()
            DownloadsGroup(
                wifiOnly, app.downloadChoices::setWifiOnly, quality, { sheet.show(Sheet.Quality) },
                summed(rememberDownloadedBooks(app), context), { motion.open(SettingsScreen.Downloads) },
            )
        }
        item { Notifications(app) }
        item {
            AboutGroup(
                BuildConfig.VERSION_NAME,
                onWhatsNew = { motion.open(SettingsScreen.WhatsNew) },
                onFeedback = { motion.open(SettingsScreen.Feedback) },
                onSupport = { openInBrowser(context, SPONSOR_URL) },
                onLicences = { motion.open(SettingsScreen.Licences) },
            )
        }
    }
}

@Composable
private fun rememberDownloadedBooks(app: UnabridgedApp): List<DownloadedBook> {
    val shelf by app.shelf.collectAsStateWithLifecycle()
    return remember(shelf) { downloadedBooks(shelf?.books.orEmpty()) }
}

/** Looks again on return, as the phone's settings may have changed. */
@Composable
private fun Notifications(app: UnabridgedApp) {
    val access = app.liveUpdates
    val playing by app.settings.playingAlert.collectAsStateWithLifecycle()
    var sleepTimer by remember { mutableStateOf(access.isOn) }
    var allowed by remember { mutableStateOf(access.notificationsOn) }
    LifecycleResumeEffect(Unit) {
        sleepTimer = access.isOn
        allowed = access.notificationsOn
        onPauseOrDispose {}
    }
    NotificationsGroup(sleepTimer, playing && allowed, access::openSettings) {
        if (allowed) app.settings.setPlayingAlert(!playing) else access.openSettings()
    }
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
