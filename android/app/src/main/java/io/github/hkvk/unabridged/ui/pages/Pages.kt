package io.github.hkvk.unabridged.ui.pages

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kyant.backdrop.backdrops.layerBackdrop
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.account.bookId
import io.github.hkvk.unabridged.book.Shelf
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.Stage
import io.github.hkvk.unabridged.ui.dock.DockFold
import io.github.hkvk.unabridged.ui.dock.Tab
import io.github.hkvk.unabridged.ui.explore.ExploreState
import io.github.hkvk.unabridged.ui.explore.Exploring
import io.github.hkvk.unabridged.ui.kit.SoftOut
import io.github.hkvk.unabridged.ui.loading.rememberTakingLong
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch

private val NO_BOOKS = Shelf(emptyList())
private const val PULL_DP = 90f

/** Where the pages are scrolled to, kept while another one shows. */
@Stable
class PagesState(val home: LazyListState, val library: LazyGridState, private val explore: ExploreState, private val scope: CoroutineScope) {
    /** Takes the pages back to where they begin. */
    fun scrollToTop() {
        explore.closeShelf()
        scope.launch { explore.list.animateScrollToItem(0) }
        scope.launch { home.animateScrollToItem(0) }
        scope.launch { library.animateScrollToItem(0) }
    }
}

@Composable
fun rememberPagesState(explore: ExploreState): PagesState {
    val home = rememberLazyListState()
    val library = rememberLazyGridState()
    val scope = rememberCoroutineScope()
    return remember { PagesState(home, library, explore, scope) }
}

@Composable
fun Pages(
    app: UnabridgedApp,
    stage: Stage,
    state: PagesState,
    query: String,
    now: NowPlaying?,
    edges: PageEdges,
    actions: BookActions,
) {
    val shelved by app.shelf.collectAsStateWithLifecycle()
    val speed by app.settings.speed.collectAsStateWithLifecycle()
    val libraryView by app.settings.libraryView.collectAsStateWithLifecycle()
    // Books in a new order are looked at from the first one.
    LaunchedEffect(Unit) { app.settings.libraryView.drop(1).collect { state.library.scrollToItem(0) } }
    val account by app.audible.account.collectAsStateWithLifecycle()
    val accountBooks by app.audible.library.books.collectAsStateWithLifecycle()
    val fetchProblem by app.accountWork.fetchProblem.collectAsStateWithLifecycle()
    val refreshing by app.audible.library.refreshing.collectAsStateWithLifecycle()
    val shelf = shelved ?: NO_BOOKS
    val whyEmpty = whyEmpty(shelved, account, accountBooks, fetchProblem, refreshing)
    val showsRefresh = rememberTakingLong(refreshing && shelf.books.isNotEmpty())
    val cards = rememberPagerState { shelf.cards.size }

    val page = LocalPageColors.current.page
    // The account button scrolls with the page, so its glass bends the colours behind the page instead.
    val colorsBehind = rememberLayerBackdrop {
        drawRect(page)
        drawContent()
    }
    Box(Modifier.fillMaxSize().layerBackdrop(colorsBehind)) {
        val pick = stage.explore.front.value?.picks?.firstOrNull()?.book?.bookId
        if (stage.dock.tab == Tab.Explore && pick != null) Ambience(remember(pick) { listOf(pick) }) { 0f }
        else Ambience(remember(shelf) { shelf.cards.map { it.id } }) { cards.currentPage + cards.currentPageOffsetFraction }
    }
    val density = LocalDensity.current.density
    val fold = remember(stage, density) { DockFold(stage.dock, density) }
    val haptics = LocalHapticFeedback.current
    val pull = remember(stage, density, actions) {
        PullToRefresh(PULL_DP * density, { stage.dock.tab != Tab.Explore && !stage.dock.searching }) {
            haptics.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate)
            actions.lookForBooks()
        }
    }
    Box(Modifier.fillMaxSize().fadeUnderStatusBar(edges.top).nestedScroll(fold).nestedScroll(pull)) {
        val dock = stage.dock
        Showing(dock.tab == Tab.Home && !dock.searching) {
            HomePage(shelf, whyEmpty, now, speed, edges, state.home, cards, colorsBehind, actions, showsRefresh)
        }
        Showing(dock.tab == Tab.Library && !dock.searching) {
            LibraryPage(shelf, whyEmpty, libraryView, speed, edges, state.library, colorsBehind, actions, showsRefresh)
        }
        Showing(dock.tab == Tab.Explore && !dock.searching) { Exploring(app, stage.explore, edges, colorsBehind, actions) }
        Showing(dock.searching) { SearchPage(shelf, whyEmpty, query, rememberStoreSearch(app, query), edges, colorsBehind, actions, showsRefresh) }
    }
}

/** Fades one page out as the next comes in, and drops it once it is gone. */
@Composable
private fun Showing(on: Boolean, page: @Composable () -> Unit) {
    val shown by animateFloatAsState(if (on) 1f else 0f, tween(220, easing = SoftOut), label = "page")
    if (shown == 0f && !on) return
    Box(
        Modifier.graphicsLayer {
            alpha = shown
            translationY = (1 - shown) * 6 * density
        },
    ) { page() }
}
