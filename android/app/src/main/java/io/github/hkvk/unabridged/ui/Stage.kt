package io.github.hkvk.unabridged.ui

import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.core.view.WindowCompat
import io.github.hkvk.unabridged.ui.bookpage.BookPageMotion
import io.github.hkvk.unabridged.ui.dock.DockMotion
import io.github.hkvk.unabridged.ui.dock.Tab
import io.github.hkvk.unabridged.ui.explore.ExploreState
import io.github.hkvk.unabridged.ui.kit.FollowBack
import io.github.hkvk.unabridged.ui.player.DOCKED
import io.github.hkvk.unabridged.ui.player.PLAYER
import io.github.hkvk.unabridged.ui.player.PlayerMotion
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

    /** What is typed in the dock's search. */
    val query = TextFieldState()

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
    FollowBack(stage.bookPage.isOpen, stage.bookPage::leanBack, stage.bookPage::close, stage.bookPage::stay)
    FollowBack(stage.player.stage != DOCKED, stage.player::leanBack, stage.player::back, stage.player::stay)
    BackHandler(stage.player.searching) { stage.player.searching = false }
    FollowBack(stage.settings.isOpen, stage.settings::leanBack, stage.settings::back, stage.settings::stay)
    FollowBack(stage.sheet.isUp, stage.sheet::leanBack, { stage.sheet.hide() }, stage.sheet::stay)
}

/** Dark icons on a light page, light ones on a dark page or over the player. */
@Composable
fun SystemBars(dark: Boolean, stage: Stage) {
    val window = LocalActivity.current?.window ?: return
    val overPlayer by remember(stage) { derivedStateOf { stage.player.open > 0.95f && !stage.settings.isOpen } }
    // Read out here: a read inside the effect wouldn't run it again when the player opens.
    val darkIcons = !dark && !overPlayer
    SideEffect {
        WindowCompat.getInsetsController(window, window.decorView).apply {
            isAppearanceLightStatusBars = darkIcons
            isAppearanceLightNavigationBars = darkIcons
        }
    }
}
