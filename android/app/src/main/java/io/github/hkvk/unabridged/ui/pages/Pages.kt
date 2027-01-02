package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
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
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kyant.backdrop.backdrops.layerBackdrop
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.account.bookId
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audiobookshelf.AbsAccount
import io.github.hkvk.unabridged.book.BookSource
import io.github.hkvk.unabridged.book.Shelf
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.Stage
import io.github.hkvk.unabridged.ui.dock.DockFold
import io.github.hkvk.unabridged.ui.dock.Tab
import io.github.hkvk.unabridged.ui.explore.ExploreState
import io.github.hkvk.unabridged.ui.explore.Exploring
import io.github.hkvk.unabridged.ui.kit.Showing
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
    val absAccount by app.abs.account.collectAsStateWithLifecycle()
    val sourceFilter by app.settings.sourceFilter.collectAsStateWithLifecycle()
    val accountBooks by app.audible.library.books.collectAsStateWithLifecycle()
    val fetchProblem by app.accountWork.fetchProblem.collectAsStateWithLifecycle()
    val audibleRefreshing by app.audible.library.refreshing.collectAsStateWithLifecycle()
    val absRefreshing by app.abs.refreshing.collectAsStateWithLifecycle()
    val refreshing = audibleRefreshing || absRefreshing
    val fullShelf = shelved ?: NO_BOOKS
    val shelf = remember(fullShelf, sourceFilter) { fullShelf.fromSource(sourceFilter) }
    val sourceLabel = when (sourceFilter) {
        null -> null
        BookSource.Audible -> "Audible"
        BookSource.Audiobookshelf -> "Audiobookshelf"
        BookSource.Local -> "Your files"
    }
    val absOfflineHost = (absAccount as? AbsAccount.Connected)?.takeIf { it.offline }?.host
        ?.takeIf { sourceFilter == null || sourceFilter == BookSource.Audiobookshelf }
    val showSourceBadges = remember(fullShelf, sourceFilter) {
        sourceFilter == null && fullShelf.books.mapTo(HashSet()) { it.source }.size > 1
    }
    val absBooks by app.abs.books.collectAsStateWithLifecycle()
    val whyEmpty = whyEmpty(shelved, account, accountBooks, fetchProblem, refreshing, absAccount, absBooks, sourceFilter)
    val showsRefresh = rememberTakingLong(refreshing && fullShelf.books.isNotEmpty())
    val cards = rememberPagerState { shelf.cards.size }

    val page = LocalPageColors.current.page
    // The account button scrolls with the page, so its glass bends the colours behind the page instead.
    val colorsBehind = rememberLayerBackdrop {
        drawRect(page)
        drawContent()
    }
    // Only the top strip behind the header has ambient colours, so the backdrop layer doesn't need the whole screen.
    Box(Modifier.fillMaxWidth().height(300.dp).layerBackdrop(colorsBehind)) {
        val picks = stage.explore.front.value?.picks.orEmpty()
        if (stage.dock.tab == Tab.Explore && picks.isNotEmpty()) with(stage.explore.picks) { Ambience(remember(picks) { picks.map { it.book.bookId } }) { currentPage + currentPageOffsetFraction } }
        else Ambience(remember(shelf) { shelf.cards.map { it.id } }) { cards.currentPage + cards.currentPageOffsetFraction }
    }
    val density = LocalDensity.current.density
    val fold = remember(stage, density) { DockFold(stage.dock, density) { !stage.selecting.on } }
    val haptics = LocalHapticFeedback.current
    val pull = remember(stage, density, actions) {
        PullToRefresh(PULL_DP * density, { stage.dock.tab != Tab.Explore && !stage.dock.searching }) {
            haptics.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate)
            actions.lookForBooks()
        }
    }
    Box(Modifier.fillMaxSize().fadeUnderStatusBar(edges.top).nestedScroll(fold).nestedScroll(pull)) {
        val dock = stage.dock
        val at = if (dock.searching) Tab.entries.size else dock.tab.ordinal
        Showing(0, at) {
            HomePage(shelf, whyEmpty, now, speed, edges, state.home, cards, colorsBehind, actions, showsRefresh, sourceLabel, showSourceBadges)
        }
        Showing(1, at) {
            LibraryPage(shelf, whyEmpty, libraryView, speed, edges, state.library, colorsBehind, actions, stage.selecting, showsRefresh, sourceLabel, absOfflineHost, showSourceBadges)
        }
        Showing(2, at) { Exploring(app, stage.explore, edges, colorsBehind, actions) }
        Showing(3, at) { SearchPage(shelf, whyEmpty, query, rememberStoreSearch(app, query), edges, colorsBehind, actions, showsRefresh, sourceLabel, showSourceBadges) }
    }
}
