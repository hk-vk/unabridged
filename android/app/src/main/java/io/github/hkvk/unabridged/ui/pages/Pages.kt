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
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kyant.backdrop.backdrops.layerBackdrop
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.account.listed
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.Stage
import io.github.hkvk.unabridged.ui.dock.Tab
import io.github.hkvk.unabridged.ui.kit.SoftOut
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/** Where the pages are scrolled to, kept while another one shows. */
@Stable
class PagesState(val home: LazyListState, val library: LazyGridState, private val scope: CoroutineScope) {
    fun scrollToTop() {
        scope.launch { home.animateScrollToItem(0) }
        scope.launch { library.animateScrollToItem(0) }
    }
}

@Composable
fun rememberPagesState(): PagesState {
    val home = rememberLazyListState()
    val library = rememberLazyGridState()
    val scope = rememberCoroutineScope()
    return remember { PagesState(home, library, scope) }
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
    val books by app.library.books.collectAsStateWithLifecycle()
    val places by app.places.all.collectAsStateWithLifecycle()
    val speed by app.settings.speed.collectAsStateWithLifecycle()
    val account by app.audible.account.collectAsStateWithLifecycle()
    val accountBooks by app.audible.library.books.collectAsStateWithLifecycle()
    // Nothing to show for the blink it takes to read the library.
    val onPhone = books ?: return
    val shelf = remember(onPhone, places, accountBooks) { shelf(onPhone, places, accountBooks.orEmpty().map { it.listed() }) }
    val whyEmpty = when {
        account !is Account.SignedIn -> Emptiness.SignedOut
        accountBooks == null -> Emptiness.FetchingAccount
        else -> Emptiness.NothingInAccount
    }
    val cards = rememberPagerState { shelf.cards.size }

    val page = LocalPageColors.current.page
    // The account button scrolls with the page, so its glass bends the colours behind the page instead.
    val colorsBehind = rememberLayerBackdrop {
        drawRect(page)
        drawContent()
    }
    Box(Modifier.fillMaxSize().layerBackdrop(colorsBehind)) {
        Ambience(shelf.cards) { cards.currentPage + cards.currentPageOffsetFraction }
    }
    Box(Modifier.fillMaxSize().fadeUnderStatusBar(edges.top).nestedScroll(stage.dock.scrolling)) {
        val dock = stage.dock
        Showing(dock.tab == Tab.Home && !dock.searching) {
            HomePage(shelf, whyEmpty, now, speed, edges, state.home, cards, colorsBehind, actions)
        }
        Showing(dock.tab == Tab.Library && !dock.searching) {
            LibraryPage(shelf, whyEmpty, speed, edges, state.library, colorsBehind, actions)
        }
        Showing(dock.searching) { SearchPage(shelf, query, edges, colorsBehind, actions) }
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
