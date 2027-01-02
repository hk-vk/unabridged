package io.github.hkvk.unabridged.ui

import android.view.WindowManager
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.core.view.WindowCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.ui.bookpage.BookPageMotion
import io.github.hkvk.unabridged.ui.dock.DockMotion
import io.github.hkvk.unabridged.ui.dock.Tab
import io.github.hkvk.unabridged.ui.explore.ExploreState
import io.github.hkvk.unabridged.ui.kit.FollowBack
import io.github.hkvk.unabridged.ui.player.DOCKED
import io.github.hkvk.unabridged.ui.player.PLAYER
import io.github.hkvk.unabridged.ui.player.PlayerMotion
import io.github.hkvk.unabridged.ui.player.READING
import io.github.hkvk.unabridged.ui.settings.SettingsMotion
import io.github.hkvk.unabridged.ui.sheet.SheetState
import kotlinx.coroutines.CoroutineScope

/** Everything that moves on the one screen the app has. */
@Stable
class Stage(scope: CoroutineScope, val settings: SettingsMotion) {
    val dock = DockMotion(scope)
    val player = PlayerMotion(scope)
    val sheet = SheetState(scope)
    val bookPage = BookPageMotion(scope)
    val explore = ExploreState()
    val selecting = Selecting()

    /** What is typed in the dock's search. */
    val query = TextFieldState()

    /** Whether the library is the page that shows, under whatever lies over it. */
    val atLibrary: Boolean get() = dock.tab == Tab.Library && !dock.searching && !bookPage.isOpen

    /** Whether something lies over the pages and the book page. */
    val covered: Boolean get() = player.stage != DOCKED || sheet.isUp || settings.isOpen

    fun showPlayer() {
        sheet.hide()
        settings.close()
        if (player.stage == DOCKED) player.go(PLAYER)
    }
}

/** What going back undoes, from the pages up. The last one that applies takes the gesture. */
@Composable
fun BackSteps(stage: Stage) {
    val dock = stage.dock
    BackHandler(dock.tab != Tab.Home && !dock.searching) { dock.choose(Tab.Home) }
    BackHandler(dock.tab == Tab.Explore && !dock.searching && stage.explore.shelf != null) { stage.explore.closeShelf() }
    BackHandler(dock.searching) { dock.choose(dock.tab) }
    BackHandler(stage.selecting.on) { stage.selecting.stop() }
    FollowBack(stage.bookPage.isOpen, stage.bookPage::leanBack, stage.bookPage::close, stage.bookPage::stay)
    FollowBack(stage.player.stage != DOCKED, stage.player::leanBack, stage.player::back, stage.player::stay)
    BackHandler(stage.player.searching) { stage.player.searching = false }
    FollowBack(stage.settings.isOpen, stage.settings::leanBack, stage.settings::back, stage.settings::stay)
    FollowBack(stage.sheet.isUp, stage.sheet::leanBack, { stage.sheet.hide() }, stage.sheet::stay)
}

/** Dark icons on a light page, and light ones on a dark page or over a dark cover. */
@Composable
fun SystemBars(dark: Boolean, stage: Stage) {
    val window = LocalActivity.current?.window ?: return
    val overCover by remember(stage) {
        derivedStateOf { with(stage.player) { coverIsDark && open > 0.95f && reading < 0.5f } && !stage.settings.isOpen }
    }
    // Read out here: a read inside the effect wouldn't run it again when the player opens.
    val darkClock = !dark && !overCover
    SideEffect {
        WindowCompat.getInsetsController(window, window.decorView).apply {
            isAppearanceLightStatusBars = darkClock
            isAppearanceLightNavigationBars = !dark
        }
    }
}

/** Keeps the screen awake while Read Along is open and playing (once a sleep timer pauses playback, this turns off too). */
internal fun shouldKeepScreenAwake(
    stage: Int,
    searching: Boolean,
    covered: Boolean,
    playing: Boolean,
): Boolean = stage == READING && !searching && !covered && playing

/** Sets WindowManager's FLAG_KEEP_SCREEN_ON directly so Android keeps the screen awake immediately without waiting for a View layout pass. */
@Composable
fun KeepScreenAwake(stage: Stage, playback: Playback) {
    val window = LocalActivity.current?.window ?: return
    val now by playback.now.collectAsStateWithLifecycle()
    val awake = shouldKeepScreenAwake(
        stage = stage.player.stage,
        searching = stage.player.searching,
        covered = stage.settings.isOpen || stage.sheet.isUp,
        playing = now?.playing == true,
    )
    DisposableEffect(window, awake) {
        if (awake) window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        onDispose { if (awake) window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) }
    }
}
