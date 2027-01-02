package io.github.hkvk.unabridged.states

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.clearAndSetSemantics
import com.kyant.backdrop.backdrops.layerBackdrop
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import io.github.hkvk.unabridged.app
import io.github.hkvk.unabridged.book.LibraryView
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.Place
import io.github.hkvk.unabridged.book.Shelf
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.ui.Selecting
import io.github.hkvk.unabridged.ui.Stage
import io.github.hkvk.unabridged.ui.dock.Tab
import io.github.hkvk.unabridged.ui.explore.ExploreFront
import io.github.hkvk.unabridged.ui.explore.ExploreState
import io.github.hkvk.unabridged.ui.pages.Emptiness
import io.github.hkvk.unabridged.ui.pages.HomePage
import io.github.hkvk.unabridged.ui.pages.LibraryPage
import io.github.hkvk.unabridged.ui.pages.PageEdges
import io.github.hkvk.unabridged.ui.pages.SearchPage
import io.github.hkvk.unabridged.ui.pages.StoreSearch
import io.github.hkvk.unabridged.ui.rememberBookActions
import io.github.hkvk.unabridged.ui.settings.SettingsMotion

private const val HOUR = 3_600_000L

private val titles = listOf(
    "The Lantern Keepers", "A Short History of Tides", "Northbound", "The Clockmaker's Second Daughter",
    "Salt", "Gardens at the End of the Line", "What the River Kept", "Eleven Quiet Rooms",
)

/** Books that exist nowhere, so nothing asks Audible about them. */
val madeUpShelf = Shelf(
    titles.mapIndexed { i, title ->
        Listing(
            id = "made-up-$i",
            title = title,
            author = "Sample Author",
            narrator = "Sample Narrator",
            lengthMs = (6 + i) * HOUR,
            addedAt = -i.toLong(),
            place = if (i < 3) Place((i + 1) * HOUR, updatedAt = -i.toLong()) else null,
            book = null,
        )
    },
)

/** A page as the app lays it out, with [tab] null for search. Nothing on it can be pressed, because its actions are the real ones. */
@Composable
fun MadeUpPage(tab: Tab?, books: Shelf?, whyEmpty: Emptiness, refreshing: Boolean = false, view: LibraryView = LibraryView()) {
    val app = LocalContext.current.app
    val scope = rememberCoroutineScope()
    val actions = rememberBookActions(app, remember { Stage(scope, SettingsMotion(scope)) })
    val page = LocalPageColors.current.page
    val behind = rememberLayerBackdrop {
        drawRect(page)
        drawContent()
    }
    val shelf = books ?: Shelf(emptyList())
    val edges = PageEdges(48f, 110f)
    Box(Modifier.fillMaxSize().clearAndSetSemantics {}) {
        Box(Modifier.fillMaxSize().layerBackdrop(behind))
        when (tab) {
            Tab.Home -> HomePage(
                shelf, whyEmpty, null, 1f, edges, rememberLazyListState(), rememberPagerState { shelf.cards.size }, behind, actions, refreshing,
            )
            Tab.Library -> LibraryPage(shelf, whyEmpty, view, 1f, edges, rememberLazyGridState(), behind, actions, remember { Selecting() }, refreshing)
            Tab.Explore -> ExploreFront(null, null, remember { ExploreState() }, edges, behind, actions) {}
            null -> SearchPage(shelf, whyEmpty, "", StoreSearch.Off, edges, behind, actions, refreshing)
        }
        Box(Modifier.fillMaxSize().pointerInput(Unit) {})
    }
}
