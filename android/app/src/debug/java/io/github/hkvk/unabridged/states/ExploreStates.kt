package io.github.hkvk.unabridged.states

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import com.kyant.backdrop.backdrops.layerBackdrop
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import io.github.hkvk.unabridged.account.Fetched
import io.github.hkvk.unabridged.app
import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.audible.Explore
import io.github.hkvk.unabridged.audible.Genre
import io.github.hkvk.unabridged.audible.Pick
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.audible.ReleaseOrder
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.Stage
import io.github.hkvk.unabridged.ui.explore.ExploreFront
import io.github.hkvk.unabridged.ui.explore.ExploreState
import io.github.hkvk.unabridged.ui.explore.StoreChoice
import io.github.hkvk.unabridged.ui.explore.StorePage
import io.github.hkvk.unabridged.ui.explore.StoreShelf
import io.github.hkvk.unabridged.ui.pages.PageEdges
import io.github.hkvk.unabridged.ui.rememberBookActions
import io.github.hkvk.unabridged.ui.settings.SettingsMotion

/** Explore and the lists it leads to, with books that exist nowhere. */
val exploreStates: Map<String, @Composable () -> Unit> = mapOf(
    "explore" to { Front(store, null) },
    "explore-loading" to { Front(null, null) },
    "explore-offline" to { Front(null, Problem.Offline) },
    "explore-signed-out" to { Front(null, Problem.SignedOut) },
    "releases" to { Listed(Fetched(books, busy = false)) },
    "releases-loading" to { Listed(Fetched()) },
    "releases-offline" to { Listed(Fetched(problem = Problem.Offline, busy = false)) },
    "releases-none" to { Listed(Fetched(emptyList(), busy = false)) },
)

private val edges = PageEdges(48f, 110f)

private val books = madeUpShelf.books.mapIndexed { i, book ->
    BookDetails(
        "store-$i", book.title, null, listOf(book.author), listOf(book.narrator), emptyList(), book.lengthMs, null, null,
        language = if (i % 3 == 2) "german" else "english",
    )
}

private val store = Explore(
    picks = listOf(Pick("Because you finished Salt", books[1]), Pick("Picked for you", books[4])),
    newReleases = books.take(4),
    popular = books.drop(4),
    bestSellers = emptyList(),
    genres = listOf("Fiction", "Mysteries", "History", "Science fiction", "Memoirs", "Fantasy", "Business").map { Genre(it, it) },
    language = "english",
)

@Composable
private fun rememberActions(): BookActions {
    val scope = rememberCoroutineScope()
    return rememberBookActions(LocalContext.current.app, remember { Stage(scope, SettingsMotion(scope)) })
}

@Composable
private fun Front(store: Explore?, problem: Problem?) {
    val page = LocalPageColors.current.page
    val behind = rememberLayerBackdrop {
        drawRect(page)
        drawContent()
    }
    Box(Modifier.fillMaxSize().layerBackdrop(behind))
    ExploreFront(store, problem, remember { ExploreState() }, edges, behind, rememberActions()) {}
}

@Composable
private fun Listed(answer: Fetched<List<BookDetails>>) =
    StorePage(remember { StoreShelf(StoreChoice(ReleaseOrder.Newest, language = "english"), answer) }, store.genres, edges, {}, rememberActions()) {}
