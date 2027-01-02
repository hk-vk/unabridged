package io.github.hkvk.unabridged.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.union
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.lerp
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import com.kyant.backdrop.backdrops.layerBackdrop
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import io.github.hkvk.unabridged.Appearance
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audible.SignIn
import io.github.hkvk.unabridged.book.BookSource
import io.github.hkvk.unabridged.readalong.GettingReady
import io.github.hkvk.unabridged.readalong.LineStyle
import io.github.hkvk.unabridged.readalong.ReadAlongState
import io.github.hkvk.unabridged.theme.DarkPage
import io.github.hkvk.unabridged.theme.LightPage
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.wearing
import io.github.hkvk.unabridged.ui.bookpage.BookPage
import io.github.hkvk.unabridged.ui.dock.DOCK_HEIGHT
import io.github.hkvk.unabridged.ui.dock.Dock
import io.github.hkvk.unabridged.ui.dock.Tab
import io.github.hkvk.unabridged.ui.dock.dockLayout
import io.github.hkvk.unabridged.ui.dock.fadeUnderDock
import io.github.hkvk.unabridged.ui.kit.LocalPlainSurfaces
import io.github.hkvk.unabridged.ui.kit.SoftOut
import io.github.hkvk.unabridged.ui.kit.pageUnder
import io.github.hkvk.unabridged.ui.kit.part
import io.github.hkvk.unabridged.ui.kit.rememberBookColors
import io.github.hkvk.unabridged.ui.kit.rememberPlainSurfaces
import io.github.hkvk.unabridged.ui.kit.silentWhen
import io.github.hkvk.unabridged.ui.pages.PageEdges
import io.github.hkvk.unabridged.ui.pages.Pages
import io.github.hkvk.unabridged.ui.pages.rememberPagesState
import io.github.hkvk.unabridged.ui.player.DOCKED
import io.github.hkvk.unabridged.ui.player.NowPlayingScreen
import io.github.hkvk.unabridged.ui.player.PLAYER
import io.github.hkvk.unabridged.ui.player.PlayerMotion
import io.github.hkvk.unabridged.ui.player.PlayerTravel
import io.github.hkvk.unabridged.ui.player.READING
import io.github.hkvk.unabridged.ui.player.placedWhile
import io.github.hkvk.unabridged.ui.player.playerLayout
import io.github.hkvk.unabridged.ui.player.rememberPlayHead
import io.github.hkvk.unabridged.ui.settings.SettingsMotion
import io.github.hkvk.unabridged.ui.settings.SettingsPage
import io.github.hkvk.unabridged.ui.settings.SettingsScreen
import io.github.hkvk.unabridged.ui.welcome.WelcomeLayer
import io.github.hkvk.unabridged.ui.welcome.WelcomeState
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first

/** [playerRequests] goes up each time something outside the app asks for the full player. */
@Composable
fun App(app: UnabridgedApp, playerRequests: StateFlow<Int>) {
    val appearance by app.settings.appearance.collectAsStateWithLifecycle()
    val accent by app.settings.accent.collectAsStateWithLifecycle()
    val dark = when (appearance) {
        Appearance.Auto -> isSystemInDarkTheme()
        Appearance.Light -> false
        Appearance.Dark -> true
    }
    val scope = rememberCoroutineScope()
    val settings = rememberSaveable(saver = SettingsMotion.saver(scope)) { SettingsMotion(scope) }
    val stage = remember { Stage(scope, settings) }
    val requests by playerRequests.collectAsStateWithLifecycle()
    LaunchedEffect(requests) {
        if (requests > 0) stage.showPlayer()
    }
    CompositionLocalProvider(
        LocalPageColors provides remember(dark, accent) { (if (dark) DarkPage else LightPage).wearing(accent) },
        LocalPlainSurfaces provides rememberPlainSurfaces(),
    ) {
        Screen(app, stage)
        SystemBars(dark, stage)
    }
}

@Composable
private fun Screen(app: UnabridgedApp, stage: Stage) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val playback = app.playback
    val now by playback.now.collectAsStateWithLifecycle()
    KeepScreenAwake(stage, playback)
    val head = rememberPlayHead(playback) {
        (stage.player.stage == READING || stage.player.reading > 0f) &&
            app.readAlong.choices.look.value.style == LineStyle.WordByWord
    }
    val query = stage.query
    val pages = rememberPagesState(stage.explore)
    val actions = rememberBookActions(app, stage)
    val welcome = remember { WelcomeState() }
    FollowSignIn(app, stage, welcome)
    FollowEnding(app, stage)
    AskWhetherOneBook(app, stage)

    val density = LocalDensity.current
    val top = WindowInsets.statusBars.union(WindowInsets.displayCutout).getTop(density) / density.density
    val bottom = WindowInsets.navigationBars.getBottom(density) / density.density
    val keyboard = WindowInsets.ime.getBottom(density) / density.density
    val width = maxWidth.value
    val height = maxHeight.value
    val dock = remember(width, height, bottom, keyboard) { dockLayout(width, height, maxOf(bottom, keyboard)) }

    val lowPlayer = Rect(dock.left, dock.barTop, dock.left + dock.width, dock.barTop + DOCK_HEIGHT)
    val focus = LocalFocusManager.current
    LaunchedEffect(stage.bookPage.isOpen) { if (stage.bookPage.isOpen) focus.clearFocus() }

    val page = LocalPageColors.current.page
    val backdrop = rememberLayerBackdrop {
        drawRect(page)
        drawContent()
    }
    val playerCoversScreen by remember(stage) { derivedStateOf { stage.player.open >= 1f } }
    Box(Modifier.fillMaxSize().placedWhile { !playerCoversScreen }.silentWhen(stage.covered || welcome.open)) {
        Box(Modifier.fillMaxSize().background(page).layerBackdrop(backdrop).fadeUnderDock(dock, page)) {
            Box(Modifier.silentWhen(stage.bookPage.isOpen).pageUnder { stage.bookPage.shown }) {
                Pages(app, stage, pages, query.text.toString(), now, PageEdges(top, dock.clearance(height)), actions)
            }
            BookPage(app, stage, now, PageEdges(top, height - lowPlayer.top + 24), actions)
        }
        val audibleAccount by app.audible.account.collectAsStateWithLifecycle()
        val sourceFilter by app.settings.sourceFilter.collectAsStateWithLifecycle()
        val showExplore = audibleAccount is Account.SignedIn && (sourceFilter == null || sourceFilter == BookSource.Audible)
        LaunchedEffect(showExplore) {
            if (!showExplore && stage.dock.tab == Tab.Explore) stage.dock.choose(Tab.Home)
        }
        // The book page has no tabs, so the dock leaves and the player takes its place. While selecting, what to do with the books does.
        val away by animateFloatAsState(if (stage.selecting.on) 1f else 0f, tween(240, easing = SoftOut), label = "dock away")
        Box(
            Modifier.fillMaxSize().silentWhen(stage.bookPage.isOpen || stage.selecting.on)
                .graphicsLayer { translationY = maxOf(stage.bookPage.shown, away) * (height - dock.barTop) * this.density },
        ) { Dock(stage.dock, dock, query, backdrop, showExplore = showExplore, onSameTab = pages::scrollToTop) }
        SelectionBar(app, stage, dock, backdrop, actions)
    }

    Box(Modifier.silentWhen(stage.covered)) {
        WelcomeLayer(app, welcome, PageEdges(top, bottom), actions::addBooks, actions::connectAbs, actions::openSettings)
    }

    now?.let { playing ->
        val readAlong = readAlongWhileOpen(app, playing.book.id, stage.player)
        val layout = remember(width, height, top, bottom, density) {
            playerLayout(width, height, top, bottom, density.fontScale)
        }
        LaunchedEffect(layout, dock) {
            stage.player.travel = PlayerTravel(dock.player(0f).top * density.density, layout.readTravel.coerceAtLeast(1f) * density.density)
            stage.player.last = if (layout.canRead) READING else PLAYER
            if (!layout.canRead && stage.player.stage == READING) stage.player.go(PLAYER)
        }
        Box(Modifier.fillMaxSize().drawBehind { drawRect(Color(0xFF120E18), alpha = stage.player.open * 0.5f) })
        // Out of the way of the welcome, and of what is typed in search.
        val dockedShows = !welcome.open && !(stage.dock.searching && keyboard > 0)
        val seen by animateFloatAsState(if (dockedShows) 1f else 0f, tween(200, easing = SoftOut), label = "docked player")
        Box(
            Modifier.silentWhen(stage.sheet.isUp || stage.settings.isOpen)
                .placedWhile { seen > 0f || stage.player.open > 0f }
                .graphicsLayer { alpha = maxOf(seen, part(stage.player.open, 0f, 0.1f)) },
        ) {
            NowPlayingScreen(
                playing, readAlong, playback, head, stage.player, layout, rememberBookColors(playing.book),
                docked = { lerp(dock.player(stage.dock.shrunk), lowPlayer, stage.bookPage.shown) },
                shrunk = { stage.dock.shrunk * (1 - stage.bookPage.shown) },
                backdrop, stage.sheet, actions,
            )
        }
    } ?: LaunchedEffect(Unit) { stage.player.go(DOCKED) }

    Box(Modifier.fillMaxSize().drawBehind { drawRect(Color.Black, alpha = stage.settings.shown * 0.22f) })
    SettingsPage(app, stage.settings, PageEdges(top, bottom), stage.sheet, actions)
    val noticeOffsetY = if (playerCoversScreen) -(bottom + 24f) else dock.player(0f).top - height - 10f
    Notices(app, now, actions, Modifier.align(Alignment.BottomCenter).offset(y = noticeOffsetY.dp))
    val context = LocalContext.current
    LifecycleResumeEffect(app, context) {
        app.accountWork.refresh()
        app.abs.refresh()
        app.updates.resumeInstallIfPermitted(context)
        onPauseOrDispose {}
    }
    Sheets(app, stage, now, head, actions)
    BackSteps(stage)
}

/** The text of the book, followed only while the listener has read along open. It stays as it was while that closes, then lets go of it. */
@Composable
private fun readAlongWhileOpen(app: UnabridgedApp, bookId: String, player: PlayerMotion): ReadAlongState {
    var shown by remember(bookId) { mutableStateOf(GettingReady) }
    val isOpen by remember(player) { derivedStateOf { player.stage == READING } }
    val isVisible by remember(player) { derivedStateOf { player.stage == READING || player.reading > 0f } }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(bookId, isOpen, lifecycle) {
        if (isOpen) lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) { app.readAlong.state.collect { shown = it } }
    }
    LaunchedEffect(isVisible) {
        if (!isVisible) shown = GettingReady
    }
    return shown
}

/** Shows a sign-in that comes back from the browser, wherever the app was, and leaves Home underneath the welcome. */
@Composable
private fun FollowSignIn(app: UnabridgedApp, stage: Stage, welcome: WelcomeState) {
    val signIn by app.audible.signIn.collectAsStateWithLifecycle()
    LaunchedEffect(signIn is SignIn.Connecting) {
        if (signIn !is SignIn.Connecting) return@LaunchedEffect
        // Without books the welcome shows it. The app may have just started, so the shelf may still have to be read.
        if (app.shelf.filterNotNull().first().books.isNotEmpty()) stage.settings.open(SettingsScreen.SignIn)
    }
    LaunchedEffect(welcome.open) {
        if (welcome.open) stage.dock.choose(Tab.Home)
    }
}
