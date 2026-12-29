package io.github.hkvk.unabridged.ui.explore

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kyant.backdrop.Backdrop
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.Showing
import io.github.hkvk.unabridged.ui.kit.rememberOnline
import io.github.hkvk.unabridged.ui.pages.PageEdges
import kotlinx.coroutines.flow.onEach

/** Audible's store. It asks again when the connection comes back or the listener signs in. */
@Composable
fun Exploring(app: UnabridgedApp, state: ExploreState, edges: PageEdges, glassBehind: Backdrop, actions: BookActions) {
    val account by app.audible.account.collectAsStateWithLifecycle()
    val online = rememberOnline()
    var tries by remember { mutableIntStateOf(0) }
    val catalogue = app.audible.catalogue
    val signedIn = account is Account.SignedIn
    LaunchedEffect(account, online, tries) {
        if (!signedIn) return@LaunchedEffect
        state.showFor(account)
        state.front.fetch(
            catalogue.explore().onEach { store ->
                app.storeBooks.saw(store.picks.map { it.book } + store.newReleases + store.popular + store.bestSellers)
            },
        )
    }
    val shelf = state.shelf
    if (account == Account.SignedOut) return ExploreFront(null, Problem.SignedOut, state, edges, glassBehind, actions) { tries++ }
    val books by app.audible.library.books.collectAsStateWithLifecycle()
    val mine = remember(books) { books.orEmpty().mapTo(HashSet()) { it.asin } }
    val at = if (shelf == null) 0 else 1
    Showing(0, at) { ExploreFront(state.front.value, state.front.problem, state, edges, glassBehind, actions, mine) { tries++ } }
    // A closed list stays in sight while it leaves.
    var last by remember { mutableStateOf(shelf) }
    if (shelf != null) SideEffect { last = shelf }
    Showing(1, at) { (shelf ?: last)?.let { StorePage(it, state.front.value?.genres.orEmpty(), edges, state::closeShelf, actions, mine, glassBehind) { tries++ } } }

    LaunchedEffect(shelf?.books, signedIn, online, tries) {
        if (shelf == null || !signedIn) return@LaunchedEffect
        val (order, genre) = shelf.choice
        val answers = if (order != null) catalogue.releases(order, genre) else catalogue.genre(genre ?: return@LaunchedEffect)
        shelf.books.fetch(answers.onEach(app.storeBooks::saw))
    }
}
