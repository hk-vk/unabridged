package io.github.hkvk.unabridged.ui.settings

import android.content.res.AssetManager
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kyant.backdrop.Backdrop
import io.github.hkvk.unabridged.BuildConfig
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.UpdateState
import io.github.hkvk.unabridged.isUpdatePromoted
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.audiobookshelf.AbsAccount
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.SoftOut
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.glassBar
import io.github.hkvk.unabridged.ui.kit.pageOver
import io.github.hkvk.unabridged.ui.kit.pageUnder
import io.github.hkvk.unabridged.ui.kit.quietBar
import io.github.hkvk.unabridged.ui.kit.silentWhen
import io.github.hkvk.unabridged.ui.pages.PageEdges
import io.github.hkvk.unabridged.ui.sheet.Sheet
import io.github.hkvk.unabridged.ui.sheet.SheetState
import io.github.hkvk.unabridged.ui.sheet.signOut
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** The desktop app's. */

@Composable
fun SettingsPage(app: UnabridgedApp, motion: SettingsMotion, edges: PageEdges, sheet: SheetState, actions: BookActions) {
    val layers = motion.layers
    layers.forEachIndexed { i, layer ->
        key(layer) {
            val gone by remember(layer) { derivedStateOf { layer.shown == 0f && !layer.isOpen } }
            val above = layers.getOrNull(i + 1)
            if (!gone) Layer(app, motion, layer, above, edges, sheet, actions)
        }
    }
}

@Composable
private fun Layer(app: UnabridgedApp, motion: SettingsMotion, layer: SettingsLayer, above: SettingsLayer?, edges: PageEdges, sheet: SheetState, actions: BookActions) = Box(
    Modifier.fillMaxSize()
        .silentWhen(above?.isOpen == true || sheet.isUp)
        .pageUnder { above?.shown ?: 0f }
        .pageOver { layer.shown }
        // Taps must not fall through to the page below.
        .pointerInput(Unit) { detectTapGestures {} }
        .background(LocalPageColors.current.page),
    Alignment.TopCenter,
) {
    val inside = PaddingValues(top = (edges.top + 8).dp, bottom = (edges.bottom + 24).dp)
    when (layer.screen) {
        SettingsScreen.Main -> Main(app, motion, sheet, inside)
        SettingsScreen.SignIn -> SignInPage(app.audible, edges, motion::back, onDone = motion::close)
        SettingsScreen.AbsSignIn -> AbsSignInPage(app.abs, inside, motion::back, onDone = motion::close)
        SettingsScreen.Downloads -> DownloadedBooksPage(rememberDownloadedBooks(app), motion::back, { actions.askToRemove(it.id) }, inside, actions::askToRemoveAllDownloads)
        SettingsScreen.WhatsNew -> WhatsNewPage(app.assets, motion::back, { motion.open(SettingsScreen.Feedback) }, inside)
        SettingsScreen.Feedback -> {
            val speed by app.settings.speed.collectAsStateWithLifecycle()
            FeedbackPage(speed, app.conversations::send, motion::back, inside)
        }
        SettingsScreen.YourFeedback -> {
            val all by app.conversations.all.collectAsStateWithLifecycle()
            LaunchedEffect(Unit) { app.conversations.check(30.seconds) }
            YourFeedbackPage(all, motion::back, {
                motion.open(SettingsScreen.Conversation, it.code)
            }, inside)
        }
        SettingsScreen.Conversation -> {
            val all by app.conversations.all.collectAsStateWithLifecycle()
            val code = layer.conversationCode.orEmpty()
            val one = all.find { it.code == code }
            // Also as answers arrive while it is being read (never while sliding out).
            LaunchedEffect(one?.answers, layer.isOpen) {
                if (layer.isOpen) one?.let { app.conversations.open(it.code) }
            }
            if (one == null) LaunchedEffect(code) { if (layer.isOpen) motion.back() }
            else key(code) { ConversationPage(one, motion::back, { app.conversations.writeBack(one.code, it) }, inside) }
        }
        SettingsScreen.Licences -> Licences(app.assets, motion, inside)
        SettingsScreen.ReadingLog -> ReadingLogScreen(app, motion, sheet, inside)
        SettingsScreen.LoggedBooks -> LoggedBooksScreen(app, motion, inside)
        SettingsScreen.Tracker -> TrackerScreen(app, motion, layer, inside)
        SettingsScreen.WhichBook -> WhichBookScreen(app, motion, layer, inside)
    }
}

@Composable
fun SettingsTitle(text: String, onBack: () -> Unit) = SettingsTitle(text, glassBehind = null, onBack = onBack)

@Composable
fun SettingsTitle(text: String, glassBehind: Backdrop?, onBack: () -> Unit) = Row(
    Modifier.fillMaxWidth().padding(start = 16.dp, end = 20.dp, bottom = 14.dp),
    Arrangement.spacedBy(12.dp),
    Alignment.CenterVertically,
) {
    val colors = LocalPageColors.current
    val button = if (glassBehind != null) Modifier.glassBar(glassBehind, colors) else Modifier.quietBar(colors)
    IconButton(R.drawable.ic_arrow_left, "Back", colors.ink, onBack, button, size = 44.dp, iconSize = 21.dp)
    Text(text, Type.page, Modifier.semantics { heading() })
}

@Composable
private fun Main(app: UnabridgedApp, motion: SettingsMotion, sheet: SheetState, inside: PaddingValues) {
    val context = LocalContext.current
    val update by app.updates.state.collectAsStateWithLifecycle()
    val dismissedUpdate by app.updates.dismissedVersion.collectAsStateWithLifecycle()
    val triggerUpdate = {
        when (val current = update) {
            is UpdateState.Available, is UpdateState.Downloading, is UpdateState.Ready -> sheet.show(Sheet.Update)
            is UpdateState.Failed -> if (current.info != null) sheet.show(Sheet.Update) else app.updates.checkNow()
            else -> app.updates.checkNow()
        }
    }
    LazyColumn(Modifier.widthIn(max = 560.dp).fillMaxSize(), contentPadding = inside) {
        item { SettingsTitle("Settings", motion::back) }
        item {
            AnimatedVisibility(
                visible = isUpdatePromoted(update, dismissedUpdate),
                enter = fadeIn(tween(180)) + expandVertically(tween(220, easing = SoftOut)),
                exit = fadeOut(tween(150)) + shrinkVertically(tween(200, easing = SoftOut)),
            ) {
                UpdateBanner(update, onClick = triggerUpdate, onDismiss = app.updates::dismiss)
            }
        }
        item {
            val account by app.audible.account.collectAsStateWithLifecycle()
            val absAccount by app.abs.account.collectAsStateWithLifecycle()
            val fetchProblem by app.accountWork.fetchProblem.collectAsStateWithLifecycle()
            val signIn = { motion.open(SettingsScreen.SignIn) }
            AccountGroup(
                account,
                fetchProblem == Problem.SignedOut,
                signIn,
                { app.accountWork.signOut(signIn) },
                { sheet.ask(signOut(hasAbs = absAccount is AbsAccount.Connected) { app.accountWork.signOut() }) },
            )
        }
        item {
            val absAccount by app.abs.account.collectAsStateWithLifecycle()
            val rows = buildList<@Composable () -> Unit> {
                when (val current = absAccount) {
                    AbsAccount.SignedOut -> add {
                        SettingsRow(
                            R.drawable.ic_plus,
                            "Connect Audiobookshelf",
                            note = "Stream and download books from your own server",
                            onClick = { motion.open(SettingsScreen.AbsSignIn) },
                        )
                    }
                    is AbsAccount.Connected -> {
                        val absRefreshing by app.abs.refreshing.collectAsStateWithLifecycle()
                        val status = when {
                            absRefreshing -> "Refreshing…"
                            current.offline -> "Offline · ${current.username} · Tap to retry"
                            else -> "${current.username} · Tap to refresh"
                        }
                        add {
                            SettingsRow(
                                R.drawable.ic_audiobookshelf,
                                current.host,
                                note = status,
                                onClick = app.abs::refresh,
                            )
                        }
                        add {
                            SettingsRow(
                                R.drawable.ic_logout,
                                "Sign out",
                                onClick = {
                                    sheet.ask(
                                        io.github.hkvk.unabridged.ui.sheet.signOutAbs(current.host) {
                                            app.abs.signOut()
                                            if (app.settings.sourceFilter.value == io.github.hkvk.unabridged.book.BookSource.Audiobookshelf) {
                                                app.settings.setSourceFilter(null)
                                            }
                                        },
                                    )
                                },
                            )
                        }
                    }
                }
            }
            SettingsGroup("Audiobookshelf", rows)
        }
        item {
            val account by app.audible.account.collectAsStateWithLifecycle()
            val absAccount by app.abs.account.collectAsStateWithLifecycle()
            val audibleSync by app.settings.audibleSync.collectAsStateWithLifecycle()
            val absSync by app.settings.absSync.collectAsStateWithLifecycle()
            SyncGroup(
                audibleSync.takeIf { account is io.github.hkvk.unabridged.audible.Account.SignedIn },
                app::setAudibleSync,
                absSync.takeIf { absAccount is AbsAccount.Connected },
                app::setAbsSync,
            )
        }
        item {
            val log by app.readingLog.state.collectAsStateWithLifecycle()
            log?.let { ReadingLogGroup(it) { motion.open(SettingsScreen.ReadingLog) } }
        }
        item {
            val appearance by app.settings.appearance.collectAsStateWithLifecycle()
            val accent by app.settings.accent.collectAsStateWithLifecycle()
            val icon by app.settings.appIcon.collectAsStateWithLifecycle()
            AppearanceGroup(appearance, app.settings::setAppearance, icon, app.settings::setAppIcon, accent, app.settings::setAccent)
        }
        item {
            val trackButtons by app.settings.trackButtons.collectAsStateWithLifecycle()
            PlaybackGroup(trackButtons, app.settings::setTrackButtons)
        }
        item {
            val choices = app.readAlong.choices
            val look by choices.look.collectAsStateWithLifecycle()
            val nameEnrichment by choices.nameEnrichment.collectAsStateWithLifecycle()
            val absBooks by app.abs.books.collectAsStateWithLifecycle()
            val absLanguages = remember(absBooks) {
                absBooks.orEmpty().mapNotNull { book ->
                    book.language?.takeIf { it.isNotBlank() }?.let(io.github.hkvk.unabridged.readalong.engine.SpokenLanguage::named)
                }
            }
            ReadAlongGroup(
                look,
                choices::setLook,
                { sheet.show(Sheet.Reading) },
                nameEnrichment,
                choices::setNameEnrichment,
                speechRows(app.readAlong.models, choices, sheet::ask, absLanguages),
            )
        }
        item {
            val wifiOnly by app.downloadChoices.wifiOnly.collectAsStateWithLifecycle()
            val quality by app.downloadChoices.quality.collectAsStateWithLifecycle()
            val account by app.audible.account.collectAsStateWithLifecycle()
            DownloadsGroup(
                wifiOnly,
                app.downloadChoices::setWifiOnly,
                quality,
                { sheet.show(Sheet.Quality) },
                summed(rememberDownloadedBooks(app), context),
                showQuality = account is io.github.hkvk.unabridged.audible.Account.SignedIn,
                onKept = { motion.open(SettingsScreen.Downloads) },
            )
        }
        item { Notifications(app) }
        item { DiscordSettings(app.discord) { sheet.show(Sheet.Discord) } }
        item {
            val hasNews by app.settings.hasNews.collectAsStateWithLifecycle()
            val conversations by app.conversations.all.collectAsStateWithLifecycle()
            AboutGroup(
                BuildConfig.VERSION_NAME,
                hasNews,
                onWhatsNew = {
                    app.settings.newsSeen()
                    motion.open(SettingsScreen.WhatsNew)
                },
                onWebsite = { openInBrowser(context, "https://unabridged.cc") },
                onFeedback = { motion.open(SettingsScreen.Feedback) },
                onSupport = { sheet.show(Sheet.Support) },
                onLicences = { motion.open(SettingsScreen.Licences) },
                update = update,
                onUpdate = triggerUpdate,
                conversations = conversations.size,
                unread = conversations.count { it.unread },
                onConversations = { motion.open(SettingsScreen.YourFeedback) },
            )
        }
        item { Colophon(BuildConfig.VERSION_NAME) }
    }
}

/** Quiet app mark at the foot of Settings, keeping Home content-first. */
@Composable
private fun Colophon(version: String) = Column(
    Modifier.fillMaxWidth().padding(top = 28.dp, bottom = 8.dp).clearAndSetSemantics {},
    Arrangement.spacedBy(4.dp),
    Alignment.CenterHorizontally,
) {
    val tint = LocalPageColors.current.soft
    Box(Modifier.size(30.dp), Alignment.Center) {
        // ic_splash fills 60/108 of its viewport, so sizing to 54dp renders the mark cleanly at 30dp.
        Image(painterResource(R.drawable.ic_splash), null, Modifier.requiredSize(54.dp), colorFilter = ColorFilter.tint(tint.copy(alpha = 0.72f)))
    }
    Text("Unabridged $version", Type.caption, color = tint.copy(alpha = 0.72f))
}

@Composable
private fun rememberDownloadedBooks(app: UnabridgedApp): List<DownloadedBook> {
    val shelf by app.shelf.collectAsStateWithLifecycle()
    val episodes by app.episodes.collectAsStateWithLifecycle()
    return remember(shelf, episodes) { downloadedBooks(shelf?.books.orEmpty() + episodes.values) }
}

/** Looks again on return, as the phone's settings may have changed. */
@Composable
private fun Notifications(app: UnabridgedApp) {
    val access = app.liveUpdates
    var sleepTimer by remember { mutableStateOf(access.isOn) }
    LifecycleResumeEffect(Unit) {
        sleepTimer = access.isOn
        onPauseOrDispose {}
    }
    NotificationsGroup(sleepTimer, access::openSettings)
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
